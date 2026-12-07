// Task 20 ownership: Host contracts: task forms compose host context-help and injected editors; chat priority exercises input_panel drag/drop and ChatMessage routing outside the task-board domain.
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
    use iced::Size;
    use iced::keyboard::Key;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn task_board_ai_create_starts_in_manual_mode() {
        let Some(mut app) =
            isolated_fixture(module_path!(), "task_board_ai_create_starts_in_manual_mode")
        else {
            return;
        };
        app.navigation_tabs.screen = crate::app::Screen::TaskBoard;
        app.task_board.task_board_create_modal_open = true;
        let mut renderer = renderer().await;
        for (locale, theme, width) in LAYOUTS {
            app.general_settings.desktop_locale = locale;
            app.appearance.app_theme = theme;
            let i18n = I18n::new(locale);
            let mut ui =
                scene(super::super::build_create_panel(&app), &mut renderer, Size::new(width, 720));
            let bounds = geometry(&mut ui, &renderer);
            locate(&bounds.labels, i18n.__("手动创建"));
            let toggle = locate(&bounds.labels, i18n.__("智能体起草"));
            assert!(!bounds.labels.iter().any(|(label, _)| label == i18n.__("生成草稿")));
            assert!(matches!(
                click(&mut ui, &mut renderer, toggle.center()).as_slice(),
                [Message::TaskBoard(TaskBoardMessage::Creation(
                    desktop_task_board::creation::Event::Ai(
                        desktop_task_board::creation::AiEvent::UseAgent(true)
                    )
                ))]
            ));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn task_board_ai_create_model_layer_places_reasoning_first() {
        use desktop_chat_input::input_panel::execution_model_picker::Action;
        use desktop_task_board::{
            composer_mode::{ComposerEntry, ComposerMode},
            creation::{AiEvent, Event},
        };
        let Some(mut app) = isolated_fixture(
            module_path!(),
            "task_board_ai_create_model_layer_places_reasoning_first",
        ) else {
            return;
        };
        super::super::super::board::board_adapter_tests::ai_create_fixture(&mut app, true);
        app.task_board.composer_modes.set(ComposerEntry::Create, ComposerMode::Advanced);
        let i18n = I18n::new(app.general_settings.desktop_locale);
        let mut renderer = renderer().await;
        let size = Size::new(640, 760);
        let mut ui = scene(super::super::build_create_panel(&app), &mut renderer, size);
        let bounds = geometry(&mut ui, &renderer);
        let skill = locate(&bounds.labels, i18n.__("使用 @create task plans"));
        assert!(matches!(
            click(&mut ui, &mut renderer, skill.center()).as_slice(),
            [Message::TaskBoard(TaskBoardMessage::Creation(Event::Ai(AiEvent::UsePlanSkill(
                true
            ))))]
        ));
        let trigger = locate(&bounds.labels, i18n.__("智能体原生模型"));
        let messages = click(&mut ui, &mut renderer, trigger.center());
        drop(ui);
        let [
            Message::TaskBoard(TaskBoardMessage::Creation(Event::Ai(AiEvent::Model(Action::Open)))),
        ] = messages.as_slice()
        else {
            panic!("model trigger did not open");
        };
        let _ = crate::app::message::task_board::update(
            &mut app,
            TaskBoardMessage::Creation(Event::Ai(AiEvent::Model(Action::Open))),
        );
        let mut ui = scene(super::super::build_create_panel(&app), &mut renderer, size);
        let bounds = geometry(&mut ui, &renderer);
        let reasoning = locate(&bounds.labels, i18n.__("推理强度"));
        let sources = locate(&bounds.labels, i18n.__("模型来源"));
        assert!(reasoning.y < sources.y);
        use iced::keyboard::{self, key::Named};
        let enter = Key::Named(Named::Enter);
        let messages = send(
            &mut ui,
            &mut renderer,
            sources.center(),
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
            Message::TaskBoard(TaskBoardMessage::Creation(Event::Ai(
                AiEvent::Generate | AiEvent::Confirm
            )))
        )));
        assert!(matches!(
            key(&mut ui, &mut renderer, Key::Named(Named::Escape), None).as_slice(),
            [Message::TaskBoard(TaskBoardMessage::Creation(Event::Ai(AiEvent::Model(
                Action::Close
            ))))]
        ));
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
            [Message::TaskBoard(TaskBoardMessage::Creation(Event::Ai(AiEvent::Confirm)))]
        ));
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
                [Message::TaskBoard(TaskBoardMessage::CreateTaskSubmitted)]
            ));
            assert!(matches!(
                click(&mut ui, &mut renderer, locate(&bounds.labels, i18n.__("取消")).center())
                    .as_slice(),
                [Message::TaskBoard(TaskBoardMessage::CreateTaskCancelled)]
            ));
            drop(ui);

            app.task_board.task_board_is_import_mode = true;
            let mut ui = scene(app.view(), &mut renderer, size);
            let bounds = geometry(&mut ui, &renderer);
            assert!(bounds.labels.iter().any(|(label, _)| {
                label.contains("priority, prompt") && label.contains("CSV/TSV")
            }));
            assert!(matches!(
                click(&mut ui, &mut renderer, locate(&bounds.labels, i18n.__("导入任务")).center())
                    .as_slice(),
                [Message::TaskBoard(TaskBoardMessage::ImportTasksSubmitted)]
            ));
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
                (
                    "任务详情",
                    "查看运行状态、日志和执行参数。",
                    "detail",
                ),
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
                [Message::TaskBoard(TaskBoardMessage::SaveEditingTask)]
            ));
            assert!(matches!(
                click_label(&mut ui, &mut renderer, "取消").as_slice(),
                [Message::TaskBoard(TaskBoardMessage::CloseTaskLogs)]
            ));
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
                // The priority row is the first of the three task mode rows
                // with a label, a spacer, and a fixed 180 px control.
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
            // DropArea emits its normal release message for both clicks.
            assert!(matches!(
                click_messages.as_slice(),
                [Message::Chat(ChatMessage::InputAreaDragDrop)]
            ));
            assert!(matches!(
                click(&mut ui, &mut renderer, input.bounds().center()).as_slice(),
                [Message::Chat(ChatMessage::InputAreaDragDrop)]
            ));
            assert!(matches!(
                key(&mut ui, &mut renderer, Key::Character("9".into()), Some("9")).as_slice(),
                [Message::Chat(ChatMessage::TaskModePriorityChanged(value))]
                    if value.len() == 4 && value.contains('9')
            ));
        }
    }
}
