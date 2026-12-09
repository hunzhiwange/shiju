use super::execution_model_picker::{Action, Agent, Catalog, Context, Picker};
use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource::{CliLocal, SessionModel},
    AcpModelSourceCapability::{Supported, Unsupported},
    AcpModelSourceRejectionReason, AcpSessionModelSelection,
};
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
    Context {
        agent: Agent::Acp { backend: "codex", sources: Some(BOTH), native_efforts: None },
        catalog,
    }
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
    assert_eq!(picker.reasoning_effort, Some(High));
    assert_eq!(
        picker.model,
        Some(AcpSessionModelSelection { source: CliLocal, ..Default::default() }),
    );
    apply(&mut picker, context, Action::Reasoning(Some(Xhigh)));
    assert_eq!(picker.reasoning_effort, Some(Xhigh));
    apply(&mut picker, context, Action::Source(SessionModel));
    assert_eq!(picker.reasoning_effort, None);
    assert!(!picker.can_submit(context));
}

#[test]
fn execution_model_picker_handles_missing_capabilities_and_gateway_efforts() {
    let mut picker = Picker::default();
    let catalog = Catalog::Ready(&[]);
    let context = Context {
        agent: Agent::Acp { backend: "codex", sources: None, native_efforts: None },
        catalog,
    };
    picker.reconcile(context);
    assert_eq!(picker.model, None);
    assert!(!picker.can_submit(context));

    let capabilities = [
        Supported { source: CliLocal },
        Unsupported { source: SessionModel, reason: AcpModelSourceRejectionReason::UnsupportedCli },
    ];
    let context = Context {
        agent: Agent::Acp {
            backend: "codex",
            sources: Some(&capabilities),
            native_efforts: Some(&[High]),
        },
        catalog,
    };
    apply(&mut picker, context, Action::Source(SessionModel));
    assert_eq!(picker.model, None);
    assert!(!picker.can_submit(context));
    apply(&mut picker, context, Action::Source(CliLocal));
    assert_eq!(picker.model.as_ref().unwrap().source, CliLocal);
    apply(&mut picker, context, Action::Reasoning(Some(Xhigh)));
    assert_eq!(picker.reasoning_effort, None);
    apply(&mut picker, context, Action::Reasoning(Some(High)));
    assert_eq!(picker.reasoning_effort, Some(High));

    picker.reconcile(Context {
        agent: Agent::Acp { backend: "codex", sources: Some(&[]), native_efforts: Some(&[High]) },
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

    fn text(&mut self, _: Option<&Id>, _: Rectangle, value: &str) {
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
async fn execution_model_picker_focus_order_and_modal_event_capture() {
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
    assert_eq!(probe.focus, Some(id("reasoning")));
    assert_eq!(
        probe.controls.iter().map(|(id, _)| id).collect::<Vec<_>>(),
        [&id("trigger"), &id("reasoning"), &id("source")],
    );
    assert!(probe.controls[1].1.y < probe.controls[2].1.y);

    let outside = Point::new(size.width - 8.0, size.height - 8.0);
    assert!(probe.controls.iter().all(|(_, bounds)| !bounds.contains(outside)));
    assert!(deliver(&mut ui, &mut renderer, key(Named::Enter), outside).is_empty());
    assert_eq!(
        deliver(&mut ui, &mut renderer, key(Named::ArrowRight), outside),
        [Form::Picker(Action::Reasoning(Some(vw_api_chat_identity::ReasoningEffortDto::None)))]
    );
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
