use crate::app::Message;
use crate::app::message::TaskBoardMessage;
use crate::app::state::TaskBoardDetailTab;
use crate::app::task::{Task, TaskStatus};
#[cfg(not(target_arch = "wasm32"))]
mod help_rollout {
    use super::super::super::modals::modals_tests::help_rollout::*;
    use super::*;
    use crate::app::i18n::I18n;
    use crate::app::message::ChatMessage;
    use desktop_task_board::detail::FORM_PROMPT_EDITOR_ID;
    use iced::advanced::widget::{Id, Operation, operation::Focusable};
    use iced::keyboard::Key;
    use iced::{Rectangle, Renderer, Size};

    struct FocusBounds {
        target: Id,
        bounds: Option<Rectangle>,
    }

    impl Operation for FocusBounds {
        fn traverse(&mut self, children: &mut dyn FnMut(&mut dyn Operation)) {
            children(self);
        }

        fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, _: &mut dyn Focusable) {
            if id == Some(&self.target) {
                self.bounds = Some(bounds);
            }
        }
    }

    fn focus_bounds(ui: &mut Ui<'_>, renderer: &Renderer, id: &'static str) -> Rectangle {
        let mut operation = FocusBounds { target: Id::new(id), bounds: None };
        ui.operate(renderer, &mut operation);
        operation.bounds.unwrap_or_else(|| panic!("missing focusable control {id}"))
    }

    fn assert_creation_mode_precedes_continue(
        ui: &mut Ui<'_>,
        renderer: &mut Renderer,
        toggle: Rectangle,
    ) {
        let continued = iced::Point::new(toggle.x + toggle.width + 32.0, toggle.center().y);
        assert!(matches!(
            click(ui, renderer, continued).as_slice(),
            [Message::TaskBoard(__inner)]
         if matches!(__inner.as_ref(), TaskBoardMessage::ToggleCloseAfterCreate(_))));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn task_board_ai_create_starts_in_manual_mode() {
        use desktop_task_board::creation::{ADD_REFERENCE_ID, AiEvent, AiReferenceAction, Event};
        use desktop_task_board::detail::reply::ReferencePicker;

        let Some(mut app) =
            isolated_fixture(module_path!(), "task_board_ai_create_starts_in_manual_mode")
        else {
            return;
        };
        app.navigation_tabs.screen = crate::app::Screen::TaskBoard;
        app.task_board.task_board_create_modal_open = true;
        app.task_board.task_board_draft.description = "Draft title".into();
        let mut renderer = renderer().await;
        for (locale, theme, width) in LAYOUTS {
            app.general_settings.desktop_locale = locale;
            app.appearance.app_theme = theme;
            let i18n = I18n::new(locale);
            let tall = width >= 640;
            let size = Size::new(width, if tall { 930 } else { 720 });
            let mut ui = scene(super::super::build_create_panel(&app), &mut renderer, size);
            let bounds = geometry(&mut ui, &renderer);
            let title = locate(&bounds.inputs, "Draft title");
            let markdown = locate(&bounds.labels, "H");
            let prompt = focus_bounds(&mut ui, &renderer, FORM_PROMPT_EDITOR_ID);
            assert!(prompt.height >= if tall { 540.0 } else { 250.0 });
            let status = locate(&bounds.labels, i18n.__("状态"));
            let project = locate(&bounds.labels, i18n.__("请选择项目"));
            let toggle = locate(&bounds.labels, i18n.__("切换到智能体"));
            let submit = locate(&bounds.labels, i18n.__("创建任务"));
            assert!(title.y + title.height <= markdown.y);
            assert!(markdown.y + markdown.height <= prompt.y);
            assert!(prompt.y + prompt.height <= status.y.min(project.y));
            assert!((status.y + status.height).max(project.y + project.height) <= toggle.y);
            assert!(submit.y + submit.height <= size.height as f32);
            assert_creation_mode_precedes_continue(&mut ui, &mut renderer, toggle);
            assert!(!bounds.labels.iter().any(|(label, _)| label == i18n.__("生成草稿")));
            let messages = click(&mut ui, &mut renderer, toggle.center());
            drop(ui);
            let [Message::TaskBoard(board)] = messages.as_slice() else {
                panic!("creation mode button did not switch to agent");
            };
            let message @ TaskBoardMessage::Creation(Event::Ai(AiEvent::UseAgent(true))) =
                board.as_ref()
            else {
                panic!("creation mode button did not switch to agent");
            };
            let _ = crate::app::message::task_board::update(&mut app, message.clone());

            let mut ui = scene(super::super::build_create_panel(&app), &mut renderer, size);
            let bounds = geometry(&mut ui, &renderer);
            locate(&bounds.inputs, "Draft title");
            let project = locate(&bounds.labels, i18n.__("请选择项目"));
            let markdown = locate(&bounds.labels, "H");
            let prompt = focus_bounds(&mut ui, &renderer, FORM_PROMPT_EDITOR_ID);
            let add = focus_bounds(&mut ui, &renderer, ADD_REFERENCE_ID);
            let tools = focus_bounds(&mut ui, &renderer, "task-create-draft-Tools");
            let skills = focus_bounds(&mut ui, &renderer, "task-create-draft-Skills");
            assert!(add.x < tools.x && tools.x < skills.x);
            assert!(matches!(
                click(&mut ui, &mut renderer, add.center()).as_slice(),
                [Message::TaskBoard(__inner)]
             if matches!(__inner.as_ref(), TaskBoardMessage::Creation(Event::Ai(AiEvent::Reference(
                    AiReferenceAction::Open(ReferencePicker::Categories(None))
                ))))));
            assert!(markdown.y + markdown.height <= prompt.y);
            assert!(prompt.y + prompt.height <= project.y);
            let toggle = locate(&bounds.labels, i18n.__("切换到手动"));
            assert!(project.y + project.height <= toggle.y);
            assert_creation_mode_precedes_continue(&mut ui, &mut renderer, toggle);
            let messages = click(&mut ui, &mut renderer, toggle.center());
            drop(ui);
            let [Message::TaskBoard(board)] = messages.as_slice() else {
                panic!("creation mode button did not switch to manual");
            };
            let message @ TaskBoardMessage::Creation(Event::Ai(AiEvent::UseAgent(false))) =
                board.as_ref()
            else {
                panic!("creation mode button did not switch to manual");
            };
            let _ = crate::app::message::task_board::update(&mut app, message.clone());
            assert!(app.task_board.create.ai.is_none());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn task_board_ai_create_model_layer_places_reasoning_first() {
        use desktop_chat_input::input_panel::execution_model_picker::Action;
        use desktop_task_board::creation::{AiEvent, Event};
        let Some(mut app) = isolated_fixture(
            module_path!(),
            "task_board_ai_create_model_layer_places_reasoning_first",
        ) else {
            return;
        };
        super::super::super::board::board_adapter_tests::ai_create_fixture(&mut app, true);
        let i18n = I18n::new(app.general_settings.desktop_locale);
        let mut renderer = renderer().await;
        let size = Size::new(640, 760);
        let mut ui = scene(super::super::build_create_panel(&app), &mut renderer, size);
        let skill_id = super::super::create_ai::PLAN_SKILL_TOGGLE_ID;
        let skill = focus_bounds(&mut ui, &renderer, skill_id);
        let prompt = focus_bounds(&mut ui, &renderer, FORM_PROMPT_EDITOR_ID);
        assert!(prompt.y + prompt.height <= skill.y);
        let messages = click(&mut ui, &mut renderer, skill.center());
        drop(ui);
        let [Message::TaskBoard(board)] = messages.as_slice() else {
            panic!("plan icon did not select the skill");
        };
        let message @ TaskBoardMessage::Creation(Event::Ai(AiEvent::UsePlanSkill(true))) =
            board.as_ref()
        else {
            panic!("plan icon did not select the skill");
        };
        let _ = crate::app::message::task_board::update(&mut app, message.clone());

        let mut ui = scene(super::super::build_create_panel(&app), &mut renderer, size);
        let skill = focus_bounds(&mut ui, &renderer, skill_id);
        assert!(matches!(
            click(&mut ui, &mut renderer, skill.center()).as_slice(),
            [Message::TaskBoard(__inner)]
         if matches!(__inner.as_ref(), TaskBoardMessage::Creation(Event::Ai(AiEvent::UsePlanSkill(
                false
            ))))));
        let bounds = geometry(&mut ui, &renderer);
        let trigger = locate(&bounds.labels, i18n.__("选择模型"));
        let messages = click(&mut ui, &mut renderer, trigger.center());
        drop(ui);
        let [Message::TaskBoard(board)] = messages.as_slice() else {
            panic!("model trigger did not open");
        };
        assert!(matches!(
            board.as_ref(),
            TaskBoardMessage::Creation(Event::Ai(AiEvent::Model(Action::Open)))
        ));
        let _ = crate::app::message::task_board::update(
            &mut app,
            TaskBoardMessage::Creation(Event::Ai(AiEvent::Model(Action::Open))),
        );
        let mut ui = scene(super::super::build_create_panel(&app), &mut renderer, size);
        let bounds = geometry(&mut ui, &renderer);
        let model = locate(&bounds.labels, "Fixture model");
        let messages = click(&mut ui, &mut renderer, model.center());
        drop(ui);
        let [Message::TaskBoard(board)] = messages.as_slice() else {
            panic!("client model was not selectable");
        };
        let message @ TaskBoardMessage::Creation(Event::Ai(AiEvent::Model(Action::Model {
            ..
        }))) = board.as_ref()
        else {
            panic!("client model was not selectable");
        };
        let _ = crate::app::message::task_board::update(&mut app, message.clone());

        let mut ui = scene(super::super::build_create_panel(&app), &mut renderer, size);
        let bounds = geometry(&mut ui, &renderer);
        let reasoning = locate(&bounds.labels, i18n.__("推理强度"));
        let provider = locate(&bounds.labels, i18n.__("供应商"));
        let (_, source) = bounds
            .labels
            .iter()
            .find(|(label, rect)| {
                label == i18n.__("客户端模型")
                    && (rect.center_y() - provider.center_y()).abs() <= 1.0
                    && rect.x < provider.x
            })
            .expect("model source switch is at the left of the picker footer");
        assert!(reasoning.y < source.y);
        use iced::keyboard::{self, key::Named};
        let enter = Key::Named(Named::Enter);
        let messages = send(
            &mut ui,
            &mut renderer,
            source.center(),
            &[iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: enter.clone(),
                modified_key: enter,
                physical_key: keyboard::key::Physical::Unidentified(
                    keyboard::key::NativeCode::Unidentified,
                ),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::COMMAND,
                text: None,
                repeat: false,
            })],
        );
        assert!(!messages.iter().any(|message| matches!(
            message,
            Message::TaskBoard(__inner)
         if matches!(__inner.as_ref(), TaskBoardMessage::Creation(Event::Ai(
                AiEvent::Generate | AiEvent::Confirm
            ))))));
        assert!(matches!(
            key(&mut ui, &mut renderer, Key::Named(Named::Escape), None).as_slice(),
            [Message::TaskBoard(__inner)]
         if matches!(__inner.as_ref(), TaskBoardMessage::Creation(Event::Ai(AiEvent::Model(
                Action::Close
            ))))));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn task_board_ai_create_renders_nested_preview_and_confirm() {
        use desktop_task_board::creation::{AiEvent, Event};
        use vw_api_agent_scheduler::AgentSchedulerTaskCreationDraft as Draft;

        fn node(title: &str, phase: Option<u16>, children: Vec<Draft>) -> Draft {
            Draft {
                title: title.into(),
                description: "Draft instructions".into(),
                subtask_phase: phase,
                children,
            }
        }

        let Some(mut app) = isolated_fixture(
            module_path!(),
            "task_board_ai_create_renders_nested_preview_and_confirm",
        ) else {
            return;
        };
        super::super::super::board::board_adapter_tests::ai_create_fixture(&mut app, false);
        let send = |app: &mut crate::app::App, event| {
            let _ = crate::app::message::task_board::update(
                app,
                TaskBoardMessage::Creation(Event::Ai(event)),
            );
        };
        send(&mut app, AiEvent::UsePlanSkill(true));
        send(&mut app, AiEvent::Generate);
        let generation = app.task_board.create.ai.as_ref().unwrap().generation.as_ref().unwrap().0;
        send(
            &mut app,
            AiEvent::DraftGenerated {
                generation,
                result: Ok(node(
                    "Root",
                    None,
                    vec![node("Child", Some(1), vec![node("Grandchild", Some(2), vec![])])],
                )),
            },
        );
        let i18n = I18n::new(app.general_settings.desktop_locale);
        let mut renderer = renderer().await;
        let mut ui =
            scene(super::super::build_create_panel(&app), &mut renderer, Size::new(420, 820));
        let bounds = geometry(&mut ui, &renderer);
        locate(&bounds.labels, i18n.__("主任务"));
        let child = locate(&bounds.inputs, "Child");
        let grandchild = locate(&bounds.inputs, "Grandchild");
        assert!(grandchild.x > child.x && grandchild.y > child.y);
        let confirm = locate(&bounds.labels, i18n.__("确认创建"));
        assert!(matches!(
            click(&mut ui, &mut renderer, confirm.center()).as_slice(),
            [Message::TaskBoard(__inner)]
         if matches!(__inner.as_ref(), TaskBoardMessage::Creation(Event::Ai(AiEvent::Confirm)))));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn task_board_create_exposes_attachment_trigger_paste_shortcut_and_draft_chips() {
        use desktop_task_board::creation::{
            ATTACHMENT_BUTTON_ID, DraftAttachment, DraftAttachmentSource, Event,
        };
        use iced::keyboard::{self, Modifiers};
        use std::sync::Arc;

        let Some(mut app) = isolated_fixture(
            module_path!(),
            "task_board_create_exposes_attachment_trigger_paste_shortcut_and_draft_chips",
        ) else {
            return;
        };
        app.navigation_tabs.screen = crate::app::Screen::TaskBoard;
        app.task_board.task_board_create_modal_open = true;
        app.task_board.task_board_draft.description = "Task with attachment".into();
        app.task_board.create.attachments.push(DraftAttachment {
            id: "att-1".into(),
            name: "screenshot.png".into(),
            size_bytes: 2048,
            source: DraftAttachmentSource::Bytes(Arc::from([1u8, 2, 3].as_slice())),
        });

        let mut renderer = renderer().await;
        let size = Size::new(640, 860);
        let mut ui = scene(super::super::build_create_panel(&app), &mut renderer, size);
        let attach = focus_bounds(&mut ui, &renderer, ATTACHMENT_BUTTON_ID);
        assert!(matches!(
            click(&mut ui, &mut renderer, attach.center()).as_slice(),
            [Message::TaskBoard(__inner)]
         if matches!(__inner.as_ref(), TaskBoardMessage::Creation(Event::PickAttachments))));

        let prompt = focus_bounds(&mut ui, &renderer, FORM_PROMPT_EDITOR_ID);
        let _ = click(&mut ui, &mut renderer, prompt.center());
        let paste_key = Key::Character("v".into());
        let paste_messages = send(
            &mut ui,
            &mut renderer,
            prompt.center(),
            &[iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: paste_key.clone(),
                modified_key: paste_key,
                physical_key: keyboard::key::Physical::Unidentified(
                    keyboard::key::NativeCode::Unidentified,
                ),
                location: keyboard::Location::Standard,
                modifiers: Modifiers::COMMAND,
                text: None,
                repeat: false,
            })],
        );
        assert!(matches!(
            paste_messages.as_slice(),
            [Message::TaskBoard(__inner)]
         if matches!(__inner.as_ref(), TaskBoardMessage::Creation(Event::Paste))));

        let bounds = geometry(&mut ui, &renderer);
        let chip = locate(&bounds.labels, "screenshot.png");
        let size_label = locate(&bounds.labels, "2.0 KiB");
        assert!(chip.x < size_label.x);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn help_rollout_24_task_forms_preserve_actions() {
        let Some(mut app) =
            isolated_fixture(module_path!(), "help_rollout_24_task_forms_preserve_actions")
        else {
            return;
        };
        let mut renderer = renderer().await;
        app.navigation_tabs.screen = crate::app::Screen::TaskBoard;
        app.task_board.task_board_draft.priority = "173".into();
        for (locale, theme, width) in LAYOUTS {
            app.general_settings.desktop_locale = locale;
            app.appearance.app_theme = theme;
            let i18n = I18n::new(locale);
            let size = Size::new(width, 1040);
            app.task_board.task_board_create_modal_open = true;
            app.task_board.task_board_is_import_mode = false;
            let mut ui = scene(app.view(), &mut renderer, size);
            let bounds = geometry(&mut ui, &renderer);
            locate(&bounds.labels, i18n.__("新建任务"));
            locate(&bounds.inputs, "173");
            assert!(matches!(
                click(&mut ui, &mut renderer, locate(&bounds.labels, i18n.__("创建任务")).center())
                    .as_slice(),
                [Message::TaskBoard(__inner)]
             if matches!(__inner.as_ref(), TaskBoardMessage::CreateTaskSubmitted)));
            assert!(matches!(
                click(&mut ui, &mut renderer, locate(&bounds.labels, i18n.__("取消")).center())
                    .as_slice(),
                [Message::TaskBoard(__inner)]
             if matches!(__inner.as_ref(), TaskBoardMessage::CreateTaskCancelled)));
            drop(ui);

            app.task_board.task_board_is_import_mode = true;
            app.task_board.task_board_import_editor =
                iced::widget::text_editor::Content::with_text("prompt\nexample");
            let mut ui = scene(app.view(), &mut renderer, size);
            let bounds = geometry(&mut ui, &renderer);
            assert!(bounds.labels.iter().any(|(label, _)| {
                label.contains("task_type") && label.contains("prompt")
            }));
            assert!(matches!(
                click(&mut ui, &mut renderer, locate(&bounds.labels, i18n.__("导入任务")).center())
                    .as_slice(),
                [Message::TaskBoard(__inner)]
             if matches!(__inner.as_ref(), TaskBoardMessage::ImportTasksSubmitted)));
            drop(ui);

            app.task_board.task_board_create_modal_open = false;
            app.task_board.task_board_detail_tab = TaskBoardDetailTab::Basic;
            app.task_board.task_board_viewing_logs = Some(Task {
                id: "fixture-task".into(),
                status: TaskStatus::Failed,
                last_error: Some("fixture execution error".into()),
                ..Task::default()
            });
            let mut ui = scene(crate::app::views::task_board::view(&app), &mut renderer, size);
            for (title, description, artifact) in [
                ("任务详情", "查看运行状态、日志和执行参数。", "detail"),
                ("任务配置", "编辑任务需求", "edit-config"),
                ("编辑行为", "保存成功后的面板处理策略。", "edit-options"),
            ] {
                check_help(&mut ui, &mut renderer, &app, size, title, description, artifact);
            }
            let bounds = geometry(&mut ui, &renderer);
            locate(&bounds.labels, "fixture-task");
            locate(
                &bounds.labels,
                &crate::app::i18n::tasks::status_label(i18n, TaskStatus::Failed),
            );
            assert!(
                bounds.labels.iter().any(|(label, _)| label.contains("fixture execution error"))
            );
            let click_label = |ui: &mut Ui<'_>, renderer: &mut iced::Renderer, label| {
                click(ui, renderer, locate(&bounds.labels, i18n.__(label)).center())
            };
            assert!(matches!(
                click_label(&mut ui, &mut renderer, "保存修改").as_slice(),
                [Message::TaskBoard(__inner)]
             if matches!(__inner.as_ref(), TaskBoardMessage::SaveEditingTask)));
            assert!(matches!(
                click_label(&mut ui, &mut renderer, "取消").as_slice(),
                [Message::TaskBoard(__inner)]
             if matches!(__inner.as_ref(), TaskBoardMessage::CloseTaskLogs)));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn help_rollout_24_chat_priority_preserves_editing() {
        let Some(mut app) =
            isolated_fixture(module_path!(), "help_rollout_24_chat_priority_preserves_editing")
        else {
            return;
        };
        let runtime = app.current_session_runtime_mut();
        runtime.task_mode_enabled = true;
        runtime.task_mode_priority = "173".into();

        let mut renderer = renderer().await;
        for (locale, theme, width) in LAYOUTS {
            app.general_settings.desktop_locale = locale;
            app.appearance.app_theme = theme;
            let size = Size::new(width, 640);
            use iced::advanced::{Layout, layout::Limits, widget::Tree};

            fn priority_row(layout: Layout<'_>) -> Option<Layout<'_>> {
                let mut children = layout.children();
                if children.len() == 3
                    && children.nth(2).is_some_and(|control| control.bounds().width == 180.0)
                {
                    return Some(layout);
                }
                layout.children().find_map(priority_row)
            }

            let mut view = crate::app::components::input_panel::view(&app);
            let mut tree = Tree::new(view.as_widget());
            let node = view.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &Limits::new(Size::ZERO, Size::new(width as f32, size.height as f32)),
            );
            let row = priority_row(Layout::new(&node)).expect("task mode priority row");
            let mut children = row.children();
            let title = children.next().unwrap();
            let input = children.nth(1).unwrap();
            let icon = title.children().nth(1).expect("priority label has a help anchor");
            let mut ui = scene(view, &mut renderer, size);
            let click_messages = check_help_at(
                &mut ui,
                &mut renderer,
                &app,
                size,
                I18n::new(locale).__("优先级"),
                icon.bounds().center(),
                "chat-priority",
            );
            assert!(matches!(
                click_messages.as_slice(),
                [Message::Chat(__inner)]
             if matches!(__inner.as_ref(), ChatMessage::InputAreaDragDrop)));
            assert!(matches!(
                click(&mut ui, &mut renderer, input.bounds().center()).as_slice(),
                [Message::Chat(__inner)]
             if matches!(__inner.as_ref(), ChatMessage::InputAreaDragDrop)));
            assert!(matches!(
                key(&mut ui, &mut renderer, Key::Character("9".into()), Some("9")).as_slice(),
                [Message::Chat(__inner)]
                    if matches!(__inner.as_ref(), ChatMessage::TaskModePriorityChanged(value) if value.len() == 4 && value.contains('9'))));
        }
    }
}

#[test]
fn acp_native_25_project_change_discards_pending_draft_and_late_reply() {
    use crate::app::message::task_board::update;
    use desktop_chat_input::input_panel::execution_model_picker::{Action, NativeReply};
    use desktop_task_board::creation::{AiEvent, Event};
    use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::AcpNativeResponse};
    let (mut app, _) = crate::app::App::new();
    super::super::board::board_adapter_tests::ai_create_fixture(&mut app, true);
    let send = |event| TaskBoardMessage::Creation(Event::Ai(event));
    for action in [Action::Open, Action::Source(AcpModelSource::CliLocal)] {
        let _ = update(&mut app, send(AiEvent::Model(action)));
    }
    let ai = app.task_board.create.ai.as_ref().unwrap();
    assert!(ai.model.native_pending());
    let scope = ai.native_scope.clone().unwrap();
    app.navigation_tabs.project_path = Some("/other".into());
    let _ = update(&mut app, TaskBoardMessage::Creation(Event::PickProject("/other".into())));
    let _ = update(
        &mut app,
        send(AiEvent::NativeLoaded(Box::new(NativeReply {
            scope,
            generation: 1,
            response: AcpNativeResponse::NoCapability,
        }))),
    );
    let ai = app.task_board.create.ai.as_ref().unwrap();
    assert!(ai.native_scope.is_none() && !ai.model.native_pending());
    assert!(ai.model.model.is_none() && ai.directory.is_none());
}

#[test]
fn acp_native_25_stage_summary_and_scheduled_creation_keep_execution_in_workflow() {
    use crate::app::message::task_board::update;
    use desktop_task_board::creation::{AiEvent, Event, ScheduleDraft};
    use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::*};
    use vw_api_task_lifecycle::{
        TaskLifecycleStepHandoffDto as Handoff, step_workflow::StepAgentExecutionOptions,
    };
    let (mut app, _) = crate::app::App::new();
    super::super::board::board_adapter_tests::ai_create_fixture(&mut app, true);
    let selection = AcpNativeSelection {
        backend: "codex".into(),
        values: vec![AcpNativeEntry {
            address: AcpNativeAddress::Model,
            value: AcpNativeValue::Select("B/执行".into()),
        }],
    };
    let handoff = Handoff::Agent {
        agent_id: "worker".into(),
        instructions: "Run".into(),
        completion_status_key: None,
        return_status_key: None,
        execution: Some(StepAgentExecutionOptions {
            acp_model_source: Some(AcpModelSource::CliLocal),
            acp_native_selection: Some(selection.clone()),
            ..Default::default()
        }),
    };
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    assert!(super::create::execution_summary(i18n, &handoff).contains("B/执行"));
    let state = &mut app.task_board.create;
    let workflow = state.settings.as_ref().unwrap().workflow().unwrap();
    let mut snapshot = desktop_task_model::workflow::task_workflow_snapshot_for_gateway(&workflow);
    snapshot
        .steps
        .iter_mut()
        .find(|s| s.status_key == workflow.initial_status_key)
        .unwrap()
        .handoff = handoff;
    state.settings.as_mut().unwrap().apply_workflow_snapshot(Some(snapshot.clone()));
    use crate::app::views::workflow_manager::{
        ProjectWorkflowDrawerEvent, WorkflowManagerMessage, update_app,
    };
    app.navigation_tabs.screen = crate::app::Screen::TaskBoard;
    let open = WorkflowManagerMessage::ProjectDrawer(ProjectWorkflowDrawerEvent::OpenStageModal {
        path: "/project-a".into(),
        status_key: workflow.initial_status_key.clone(),
    });
    let _ = update_app(&mut app, open);
    assert!(app.task_board.create.editing_handoff);
    assert!(crate::app::impls::task_board_paste_shortcut(&app).is_none());
    assert_eq!(app.workflow_manager.project_handoff_modal_path(), Some("/project-a"));
    let _ = update_app(
        &mut app,
        WorkflowManagerMessage::ProjectDrawer(ProjectWorkflowDrawerEvent::Close),
    );
    let state = &mut app.task_board.create;
    assert!(!state.editing_handoff);
    assert_eq!(state.settings.as_ref().unwrap().workflow_snapshot.as_ref(), Some(&snapshot));
    state.schedule = Some(ScheduleDraft { date: Some("2099-01-01".into()), time: "12:00".into() });
    let mut draft = vw_api_agent_scheduler::AgentSchedulerTaskCreationDraft {
        title: "Title".into(),
        description: "Body".into(),
        subtask_phase: None,
        children: vec![],
    };
    draft.children.push(draft.clone());
    state.ai.as_mut().unwrap().preview = Some(draft.into());
    let confirm = TaskBoardMessage::Creation(Event::Ai(AiEvent::Confirm));
    let _ = update(&mut app, confirm.clone());
    assert!(app.task_board.create.retry_request.is_none());
    let schedule = app.task_board.create.schedule.take();
    let _ = update(&mut app, confirm.clone());
    let state = &mut app.task_board.create;
    assert_eq!(state.retry_tree_draft.as_ref().unwrap().children.len(), 1);
    let tree_request = state.retry_request.clone().unwrap();
    assert!(tree_request.acp_native_selection.is_none());
    assert!(tree_request.next_scheduled_at.is_none());
    state.submitting = false;
    let _ = update(&mut app, confirm.clone());
    assert_eq!(app.task_board.create.retry_request.as_ref(), Some(&tree_request));
    app.task_board.create.submitting = false;
    app.task_board.create.schedule = schedule;
    app.task_board.create.ai.as_mut().unwrap().preview.as_mut().unwrap().children.clear();
    app.task_board.task_board_draft.acp_native_selection = Some(Some(selection));
    let _ = update(&mut app, confirm);
    let request = app.task_board.create.retry_request.as_ref().unwrap();
    assert!(request.next_scheduled_at.is_some());
    assert!(request.acp_native_selection.is_none() && request.assigned_to.is_none());
    assert!(!request.metadata.to_string().contains("acp_native_selection"));
}
