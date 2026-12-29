use super::ui_driver::*;
use crate::input_panel::{acp_options, model_views, send_message};
use config_ui::DesktopLocale;
use desktop_i18n::I18n;
use desktop_settings_providers::state::{ModelSettingsState, ModelSummary, ProviderModelsSummary};
use iced::keyboard::{Key, key::Named};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Element, Length, Point, Renderer, Size, Theme};
use vw_api_acp_model::{
    acp_model_source::{AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason},
    acp_session::{AcpAccessStatus, AcpAccessSupport, AcpChoice, AcpOptionKind, AcpSessionOption},
};
#[derive(Debug, Clone)]
enum Message {
    Acp(acp_options::Action),
    Send(send_message::Message),
    #[allow(dead_code)]
    Model(model_views::Action),
    Agent,
    #[allow(dead_code)]
    Help(crate::input_panel::task_mode::Message),
}
const CONFIG_ID: &str = "fixture/backend-option";
const NEXT_VALUE: &str = "fixture/backend-value-2";
struct Fixture {
    runtime: desktop_session::session::agent::SessionRuntimeState<()>,
    model_settings: ModelSettingsState,
    desktop_locale: DesktopLocale,
    app_theme: Theme,
    permission_context: bool,
}
impl Default for Fixture {
    fn default() -> Self {
        Self {
            runtime: desktop_session::session::agent::SessionRuntimeState::new(),
            model_settings: Default::default(),
            desktop_locale: DesktopLocale::SimplifiedChinese,
            app_theme: Theme::Dark,
            permission_context: false,
        }
    }
}
impl Fixture {
    fn current_session_runtime_mut(
        &mut self,
    ) -> &mut desktop_session::session::agent::SessionRuntimeState<()> {
        &mut self.runtime
    }
}
fn fixture() -> Fixture {
    let mut app = Fixture::default();
    let runtime = app.current_session_runtime_mut();
    runtime.draft = Some(desktop_session::session::agent::SessionDraft {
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

impl Fixture {
    fn started(&self) -> bool {
        desktop_session::session::runtime::current_session_has_started(
            Some(&self.runtime),
            true,
            false,
        )
    }
    fn state(&self) -> acp_options::OptionsState<'_> {
        let runtime = &self.runtime;
        acp_options::OptionsState {
            i18n: I18n::new(self.desktop_locale),
            acp_agent: runtime.acp_agent.as_deref(),
            acp_options: &runtime.acp_options_state.options,
            acp_model_source: runtime.acp_model_source,
            is_requesting: runtime.request_lifecycle.is_requesting,
            acp_options_pending: runtime.acp_options_state.pending,
            source_pending: runtime.acp_options_state.source_pending.is_some(),
            full_access_enabled: runtime.full_access_enabled,
        }
    }
    fn source(&self) -> Element<'_, Message> {
        let i18n = I18n::new(self.desktop_locale);
        acp_options::source_controls(
            &self.state(),
            self.started(),
            |title, description| {
                let title = i18n.__(title);
                let help: Element<'_, crate::input_panel::task_mode::Message> =
                    desktop_ui_controls::system_settings_common::help::settings_selectable_help_label(
                        i18n,
                        &self.app_theme,
                        title,
                        desktop_ui_controls::system_settings_common::settings_field_label(title),
                        description,
                    )
                    .wrap()
                    .into();
                help.map(Message::Help)
            },
            Message::Acp,
        )
    }
    fn modal<'a>(&'a self, base: Element<'a, Message>) -> Element<'a, Message> {
        let runtime = &self.runtime;
        let can_change = self.permission_context
            && !runtime.request_lifecycle.is_requesting
            && !runtime.full_access_saving
            && !runtime.acp_options_state.pending
            && runtime.acp_options_state.source_pending.is_none();
        acp_options::with_session_modal(
            &self.state(),
            self.started(),
            base,
            can_change,
            self.source(),
            Message::Acp,
            Message::Send,
        )
    }
    fn overlay(&self) -> Element<'_, Message> {
        let runtime = &self.runtime;
        let popover = model_views::model_popover_content(
            model_views::ModelPopoverInput {
                settings: &self.model_settings,
                i18n: I18n::new(self.desktop_locale),
                cli_local: runtime.acp_agent.is_some()
                    && runtime.acp_model_source == AcpModelSource::CliLocal,
                started: self.started(),
                can_select: model_views::can_select_model(&self.state(), self.started()),
                is_acp: runtime.acp_agent.is_some(),
            },
            "fixture/model-00",
            acp_options::source_switch(&self.state(), self.started(), Message::Acp),
            None,
            Message::Model,
        );
        let toggle = model_views::model_toggle_button(
            I18n::new(self.desktop_locale),
            &self.model_settings.providers,
            runtime.acp_agent.is_some() && runtime.acp_model_source == AcpModelSource::CliLocal,
            "fixture/model-00",
            true,
            None,
            Message::Model,
        );
        let overlay = desktop_ui_controls::overlays::AboveOverlay::new(toggle, popover)
            .show(true)
            .block_background_events(true)
            .gap(6.0)
            .on_close(Message::Agent);
        column![
            row![
                Space::new().width(Length::Fill),
                button(text("fixture send")).on_press(Message::Agent)
            ],
            Space::new().height(Length::Fill),
            overlay
        ]
        .padding(10)
        .into()
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_42_preserves_values_and_disabled_states() {
    if !isolated(&format!("{}::ui_refresh_42_preserves_values_and_disabled_states", module_path!()))
    {
        return;
    }
    let mut app = fixture();
    let options = &mut app.current_session_runtime_mut().acp_options_state.options.options;
    let extra_option = AcpSessionOption {
        kind: AcpOptionKind::Config { id: "fixture/extra-option".into() },
        name: "其他选项".into(),
        current: "0".into(),
        choices: (0..10)
            .map(|index| AcpChoice { id: index.to_string(), name: format!("选项 {index}") })
            .collect(),
    };
    options.insert(0, extra_option);
    let mut renderer = renderer().await;
    let size = Size::new(420, 420);
    for (requesting, pending, theme) in
        [(false, false, Theme::Light), (true, false, Theme::Dark), (false, true, Theme::Dark)]
    {
        let runtime = app.current_session_runtime_mut();
        runtime.acp_options_state.open = true;
        runtime.request_lifecycle.is_requesting = requesting;
        runtime.acp_options_state.pending = pending;
        let base = container(Space::new()).width(Length::Fill).height(Length::Fill).into();
        let mut ui = scene(app.modal(base), &mut renderer, size);
        let layout = bounds(&mut ui, &renderer);
        let viewport = viewport(size);
        let title = label(&layout, "ACP 会话选项");
        let close = label(&layout, "关闭");
        let body = layout.scrolls[0].1;
        inside(title, viewport);
        inside(close, viewport);
        assert!(title.y + title.height < body.y && close.y > body.y + body.height);
        capture(
            &mut ui,
            &mut renderer,
            &theme,
            size,
            &format!("acp-{requesting}-{pending}"),
            Point::ORIGIN,
        );
        scroll(&mut ui, &mut renderer, body.center(), -1500.0);
        let layout = bounds(&mut ui, &renderer);
        assert!(layout.scrolls[0].2.y > 0.0);
        assert_eq!(close, label(&layout, "关闭"));
        let offset = layout.scrolls[0].2;
        let selected = label(&layout, "✓ 當前選項").center() - offset;
        let choice = label(&layout, "待選選項").center() - offset;
        assert!(body.contains(selected) && body.contains(choice));
        hover(&mut ui, &mut renderer, choice);
        capture(
            &mut ui,
            &mut renderer,
            &theme,
            size,
            &format!("acp-scrolled-{requesting}-{pending}"),
            choice,
        );
        assert!(click(&mut ui, &mut renderer, selected).is_empty());
        let selected = click(&mut ui, &mut renderer, choice);
        if requesting || pending {
            assert!(selected.is_empty(), "{selected:?}");
        } else {
            assert!(matches!(
                selected.as_slice(),
                [Message::Acp(acp_options::Action::AcpOptionSelected(selection))]
                    if selection.kind == (AcpOptionKind::Config { id: CONFIG_ID.into() })
                        && selection.value == NEXT_VALUE
            ));
        }
        assert!(matches!(
            click(&mut ui, &mut renderer, close.center()).as_slice(),
            [Message::Acp(acp_options::Action::AcpOptionsClose)]
        ));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_42_acp_permission_modes_reflect_grant_without_readback_copy() {
    if !isolated(&format!(
        "{}::ui_refresh_42_acp_permission_modes_reflect_grant_without_readback_copy",
        module_path!()
    )) {
        return;
    }
    let mut app = fixture();
    app.permission_context = true;
    let mut renderer = renderer().await;
    let size = Size::new(520, 560);
    for (full, busy, support, theme) in [
        (false, false, AcpAccessSupport::Failed, Theme::Light),
        (true, false, AcpAccessSupport::Partial, Theme::Dark),
        (true, true, AcpAccessSupport::Native, Theme::Light),
    ] {
        let runtime = app.current_session_runtime_mut();
        runtime.acp_options_state.open = true;
        runtime.request_lifecycle.is_requesting = busy;
        runtime.full_access_enabled = full;
        runtime.acp_options_state.options.access_status = Some(AcpAccessStatus {
            requested: full,
            backend: "fixture".into(),
            version: Some("1.0".into()),
            support,
            explanation: "后端权限实测状态".into(),
        });
        runtime.acp_options_state.options.options.truncate(1);
        runtime.acp_options_state.options.options.push(AcpSessionOption {
            kind: AcpOptionKind::Mode,
            name: "供应商原生模式".into(),
            current: "bypass".into(),
            choices: vec![AcpChoice { id: "bypass".into(), name: "绕过审批".into() }],
        });
        let base = container(Space::new()).width(Length::Fill).height(Length::Fill).into();
        let mut ui = scene(app.modal(base), &mut renderer, size);
        let layout = bounds(&mut ui, &renderer);
        let (selected, other) = if full {
            ("✓ 完全访问权限", "审批模式")
        } else {
            ("✓ 审批模式", "完全访问权限")
        };
        let selected = label(&layout, selected).center();
        let other = label(&layout, other).center();
        assert!(!layout.labels.iter().any(|(value, _)| {
            value.starts_with("生效能力：")
                || value.starts_with("审批模式自动允许")
                || value == "供应商原生模式"
        }));
        capture(&mut ui, &mut renderer, &theme, size, &format!("permission-{full}-{busy}"), other);
        assert!(click(&mut ui, &mut renderer, selected).is_empty());
        let actions = click(&mut ui, &mut renderer, other);
        if busy {
            assert!(actions.is_empty());
        } else {
            assert!(matches!(
                actions.as_slice(),
                [Message::Send(send_message::Message::ToggleFullAccessPermission)]
            ));
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn help_rollout_09_session_model_source_groups_status_in_help() {
    if !isolated(&format!(
        "{}::help_rollout_09_session_model_source_groups_status_in_help",
        module_path!()
    )) {
        return;
    }
    let mut app = fixture();
    let mut renderer = renderer().await;
    let size = Size::new(420, 600);
    for (locale, theme) in
        [(DesktopLocale::English, Theme::Dark), (DesktopLocale::SimplifiedChinese, Theme::Light)]
    {
        app.desktop_locale = locale;
        app.app_theme = theme.clone();
        let i18n = I18n::new(locale);
        let runtime = app.current_session_runtime_mut();
        runtime.acp_options_state.open = true;
        runtime.acp_model_source = AcpModelSource::SessionModel;
        let base = container(Space::new()).width(Length::Fill).height(Length::Fill).into();
        let mut ui = scene(app.modal(base), &mut renderer, size);
        let layout = bounds(&mut ui, &renderer);
        label(&layout, &format!("✓ {}", i18n.__("审批模式")));
        for detail in [
            i18n.__("审批模式自动允许符合工作区安全边界的普通文件编辑；其他操作仍可能要求审批或被拒绝。"),
            i18n.__("请先配置供应商凭据"),
            i18n.__("切换来源将创建新的 ACP 会话；原生上下文不继承"),
            app.runtime.model.as_str(),
        ] {
            assert!(!layout.labels.iter().any(|(text, _)| text.contains(detail)), "{detail}");
        }
        let heading = label(&layout, i18n.__("模型来源"));
        let icon = Point::new(heading.x + heading.width + 15.0, heading.center_y());
        let now = iced::time::Instant::now();
        let frame = |ui: &mut Ui<'_, Message>, renderer: &mut Renderer, suffix: &str| {
            capture_at(
                ui,
                renderer,
                &theme,
                size,
                &format!("help-09-{locale:?}-model-source-{suffix}"),
                Point::ORIGIN,
                now,
            )
        };
        let idle = frame(&mut ui, &mut renderer, "idle");
        assert!(click(&mut ui, &mut renderer, icon).is_empty());
        assert!(idle != frame(&mut ui, &mut renderer, "open"), "model source help must open");
        assert!(
            key(&mut ui, &mut renderer, Point::ORIGIN, Key::Named(Named::Escape), None).is_empty()
        );
        assert!(
            idle == frame(&mut ui, &mut renderer, "closed"),
            "Escape must dismiss model source help"
        );
        assert!(
            click(&mut ui, &mut renderer, label(&layout, i18n.__("智能体原生模型")).center())
                .is_empty()
        );
        assert!(matches!(
            click(&mut ui, &mut renderer, label(&layout, i18n.__("关闭")).center()).as_slice(),
            [Message::Acp(acp_options::Action::AcpOptionsClose)]
        ));
        drop(ui);

        let footer_source = |layout: &Bounds, source: &str| {
            let connect = label(layout, i18n.__("供应商"));
            layout.labels.iter().find_map(|(name, rect)| {
                (name.as_str() == source
                    && (rect.center_y() < connect.center_y() - 1.0
                        || ((rect.center_y() - connect.center_y()).abs() <= 1.0
                            && rect.x < connect.x)))
                    .then_some(*rect)
            }).expect("the current source appears before the provider controls")
        };
        let mut client = scene(app.overlay(), &mut renderer, size);
        let layout = bounds(&mut client, &renderer);
        let heading = footer_source(&layout, i18n.__("客户端模型"));
        let provider = label(&layout, i18n.__("供应商"));
        let models = label(&layout, i18n.__("模型"));
        let search = layout.inputs[0].1;
        assert!(models.x > provider.x && provider.x > heading.x + heading.width);
        assert!((search.x + search.width - models.x - models.width - 3.0).abs() <= 1.0);
        drop(client);

        app.current_session_runtime_mut().acp_model_source = AcpModelSource::CliLocal;
        let mut popover = scene(app.overlay(), &mut renderer, size);
        let layout = bounds(&mut popover, &renderer);
        let heading = footer_source(&layout, i18n.__("智能体原生模型"));
        let icon = Point::new(heading.x + heading.width + 15.0, heading.center_y());
        let idle = frame(&mut popover, &mut renderer, "popover-idle");
        assert!(click(&mut popover, &mut renderer, icon).is_empty());
        assert!(
            idle != frame(&mut popover, &mut renderer, "popover-open"),
            "model popover help must open"
        );
        assert!(
            key(&mut popover, &mut renderer, Point::ORIGIN, Key::Named(Named::Escape), None)
                .is_empty()
        );
        assert!(idle == frame(&mut popover, &mut renderer, "popover-closed"));
        assert!(matches!(
            click(&mut popover, &mut renderer, heading.center()).as_slice(),
            [Message::Acp(acp_options::Action::AcpModelSourceSelected(
                AcpModelSource::SessionModel
            ))]
        ));
        drop(popover);

        let draft = app.current_session_runtime_mut().draft.take();
        let mut locked = scene(app.overlay(), &mut renderer, size);
        let layout = bounds(&mut locked, &renderer);
        let heading = footer_source(&layout, i18n.__("智能体原生模型"));
        assert!(click(&mut locked, &mut renderer, heading.center()).is_empty());
        let icon = Point::new(heading.x + heading.width + 15.0, heading.center_y());
        let idle = frame(&mut locked, &mut renderer, "locked-idle");
        assert!(click(&mut locked, &mut renderer, icon).is_empty());
        assert!(idle != frame(&mut locked, &mut renderer, "locked-open"));
        drop(locked);
        app.current_session_runtime_mut().draft = draft;
    }
}

#[test]
fn acp_native_08_started_session_locks_client_but_obeys_native_busy_state() {
    let mut app = fixture();
    assert!(!model_views::can_select_model(&app.state(), true));
    app.runtime.acp_model_source = AcpModelSource::CliLocal;
    assert!(!model_views::can_select_model(&app.state(), true));
    app.runtime.acp_options_state.options.model_source_capabilities = vec![
        AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal },
    ];
    assert!(model_views::can_select_model(&app.state(), true));
    app.runtime.acp_options_state.pending = true;
    assert!(!model_views::can_select_model(&app.state(), true));
}
