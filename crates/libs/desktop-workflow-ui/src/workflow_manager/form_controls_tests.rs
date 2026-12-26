use super::{
    HandoffIdentity, HandoffKind, Message, StatusCategory, StepHandoff, TaskWorkflowRegistry,
    WorkflowManagerState, build_status_row, lifecycle_workflow_dto_from_owned_workflow, update,
};
use super::{
    WorkflowDraft, WorkflowDraftStatus, WorkflowManagerMessage, build_draft_editor,
    owned_workflow_from_draft,
};
use config_ui::DesktopLocale;
use desktop_i18n::I18n;
use desktop_task_model::StatusRole;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::operation::{Focusable, Operation};
use iced::advanced::{
    Layout, clipboard, layout,
    widget::{Id, Tree},
};
use iced::keyboard::{self, Key, key::Named};
use iced::{Element, Event, Font, Point, Rectangle, Renderer, Size, Theme, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

struct FocusControl(Rectangle);

impl Operation for FocusControl {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(
        &mut self,
        _id: Option<&iced::advanced::widget::Id>,
        bounds: Rectangle,
        state: &mut dyn Focusable,
    ) {
        if bounds == self.0 {
            state.focus();
        } else {
            state.unfocus();
        }
    }
}

struct FindText<'a>(&'a str, Option<Rectangle>);

impl Operation for FindText<'_> {
    fn traverse(&mut self, children: &mut dyn FnMut(&mut dyn Operation)) {
        children(self);
    }

    fn text(&mut self, _: Option<&iced::advanced::widget::Id>, bounds: Rectangle, value: &str) {
        if value == self.0 {
            self.1 = Some(bounds);
        }
    }
}

struct FindContainer(Id, Option<Rectangle>);

impl Operation for FindContainer {
    fn traverse(&mut self, children: &mut dyn FnMut(&mut dyn Operation)) {
        children(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.0) {
            self.1 = Some(bounds);
        }
    }
}

struct EditorScene<'a> {
    ui: UserInterface<'a, Message, Theme, Renderer>,
    layout: layout::Node,
    size: Size<u32>,
}

impl<'a> EditorScene<'a> {
    fn new(mut view: Element<'a, Message>, renderer: &mut Renderer, width: u32) -> Self {
        let size = Size::new(width, 1280);
        let bounds = Size::new(size.width as f32, size.height as f32);
        let mut tree = Tree::new(view.as_widget());
        let layout = view.as_widget_mut().layout(
            &mut tree,
            renderer,
            &layout::Limits::new(Size::ZERO, bounds),
        );
        let ui = UserInterface::build(view, bounds, Cache::new(), renderer);
        Self { ui, layout, size }
    }

    fn bounds(&self, path: &[usize]) -> Rectangle {
        path.iter()
            .fold(Layout::new(&self.layout), |node, &index| {
                node.children().nth(index).unwrap_or_else(|| panic!("missing layout {path:?}"))
            })
            .bounds()
    }

    fn send(&mut self, renderer: &mut Renderer, event: Event) -> Vec<Message> {
        self.send_at(renderer, &[event], mouse::Cursor::Unavailable)
    }

    fn send_at(
        &mut self,
        renderer: &mut Renderer,
        events: &[Event],
        cursor: mouse::Cursor,
    ) -> Vec<Message> {
        let mut messages = Vec::new();
        self.ui.update(events, cursor, renderer, &mut clipboard::Null, &mut messages);
        messages
    }

    fn click(
        &mut self,
        renderer: &mut Renderer,
        point: Point,
        button: mouse::Button,
    ) -> Vec<Message> {
        self.send_at(
            renderer,
            &[
                Event::Mouse(mouse::Event::ButtonPressed(button)),
                Event::Mouse(mouse::Event::ButtonReleased(button)),
            ],
            mouse::Cursor::Available(point),
        )
    }

    fn text_bounds(&mut self, renderer: &Renderer, value: &str) -> Option<Rectangle> {
        let mut find = FindText(value, None);
        self.ui.operate(renderer, &mut find);
        find.1
    }

    fn container_bounds(&mut self, renderer: &Renderer, id: impl Into<Id>) -> Option<Rectangle> {
        let mut find = FindContainer(id.into(), None);
        self.ui.operate(renderer, &mut find);
        find.1
    }

    fn key(&mut self, renderer: &mut Renderer, key: Key, text: Option<&str>) -> Vec<Message> {
        self.send(
            renderer,
            Event::Keyboard(keyboard::Event::KeyPressed {
                modified_key: key.clone(),
                key,
                physical_key: keyboard::key::Physical::Unidentified(
                    keyboard::key::NativeCode::Unidentified,
                ),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::empty(),
                text: text.map(Into::into),
                repeat: false,
            }),
        )
    }

    fn capture(&mut self, renderer: &mut Renderer, theme: &Theme) -> Vec<u8> {
        self.send(
            renderer,
            Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now())),
        );
        self.ui.draw(
            renderer,
            theme,
            &Style { text_color: theme.palette().text },
            mouse::Cursor::Unavailable,
        );
        renderer.screenshot(self.size, 1.0, theme.palette().background)
    }

    fn open_menu(
        &mut self,
        renderer: &mut Renderer,
        theme: &Theme,
        trigger: Rectangle,
        name: &str,
    ) {
        self.ui.operate(renderer, &mut FocusControl(trigger));
        let closed = self.capture(renderer, theme);
        assert!(self.key(renderer, Key::Named(Named::Enter), None).is_empty());
        let open = self.capture(renderer, theme);

        assert_ne!(closed, open, "{name} menu should open on Enter");
    }
}

#[test]
fn draft_step_tabs_follow_add_move_and_confirmed_removal() {
    use super::WorkflowManagerMessage::*;

    let mut registry = TaskWorkflowRegistry::new();
    let mut state = WorkflowManagerState::from_registry(&registry);
    update(&mut state, &mut registry, StartNew);
    let mut unused = WorkflowDraftStatus::new("unused", "Unused", StatusRole::Custom);
    unused.in_workflow = false;
    state.draft.as_mut().unwrap().statuses.push(unused);
    for key in ["a", "b"] {
        let step = WorkflowDraftStatus::new(key, key, StatusRole::Custom);
        update(&mut state, &mut registry, AddDraftStatus(step));
    }
    let active = |state: &WorkflowManagerState| state.draft.as_ref().unwrap().active_status();
    assert_eq!(active(&state), 1);
    update(&mut state, &mut registry, SelectDraftStep(0));
    assert_eq!(active(&state), 0);
    update(&mut state, &mut registry, MoveDraftStatusDown(0));
    assert_eq!(active(&state), 1);
    assert_eq!(state.draft.as_ref().unwrap().statuses[1].key, "a");
    update(&mut state, &mut registry, RemoveDraftStatus(1));
    assert_eq!(active(&state), 1);
    update(&mut state, &mut registry, ConfirmPendingAction);
    assert_eq!(active(&state), 0);
    assert_eq!(state.draft.as_ref().unwrap().statuses[0].key, "b");
    update(&mut state, &mut registry, AddBlankStatus);
    assert_eq!(active(&state), 1);
    assert!(!state.draft.as_ref().unwrap().statuses[2].in_workflow);
}

#[test]
fn step_handoffs_survive_save_and_reopen() {
    let mut draft = WorkflowDraft::empty();
    draft.id = "handoff".into();
    draft.label = "Handoff".into();
    draft.statuses = vec![
        WorkflowDraftStatus::new("triage", "Triage", StatusRole::Backlog),
        WorkflowDraftStatus::new("work", "Work", StatusRole::Custom),
        WorkflowDraftStatus::new("done", "Done", StatusRole::Done),
    ];
    draft.statuses[0].handoff = StepHandoff::Member { member_id: "alice".into() };
    draft.statuses[1].handoff = StepHandoff::Agent {
        agent_id: "worker".into(),
        instructions: "Review the change".into(),
        completion_status_key: Some("done".into()),
        return_status_key: Some("triage".into()),
        execution: None,
    };
    let saved = owned_workflow_from_draft(&draft).expect("valid step workflow");
    let dto = lifecycle_workflow_dto_from_owned_workflow(saved.clone());
    dto.validate().expect("new contract");
    let wire = serde_json::to_string(&dto).unwrap();
    let decoded: super::TaskLifecycleWorkflowDto = serde_json::from_str(&wire).unwrap();
    assert_eq!(decoded, dto);
    let reopened = WorkflowDraft::from_workflow(saved.into());
    for (before, after) in draft.statuses.iter().zip(&reopened.statuses) {
        assert_eq!(before.handoff, after.handoff);
    }
    assert_eq!(reopened.initial_status_key, "triage");
    let mut reordered = dto;
    reordered.initial_status_key = "work".into();
    reordered.steps.swap(0, 1);
    let mut registry = TaskWorkflowRegistry::new();
    let mut owned = owned_workflow_from_draft(&draft).unwrap();
    owned.initial_status_key = reordered.initial_status_key;
    owned.steps = reordered.steps;
    registry.replace_custom_workflows(vec![owned]).unwrap();
    let reopened = WorkflowDraft::from_workflow(registry.workflow_by_id("handoff").unwrap());
    assert_eq!(reopened.statuses[0].key, "work");
    assert_eq!(reopened.initial_status_key, "work");
}

#[tokio::test]
async fn handoff_composer_step_form_shows_fields_in_all_locales_and_themes() {
    {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        for font in desktop_assets::fonts::load_all() {
            fonts.load_font(font);
        }
    }
    let mut renderer =
        Renderer::new(Font::with_name("Noto Sans CJK SC"), 14.0.into(), Some("tiny-skia"))
            .await
            .unwrap();
    for locale in [
        DesktopLocale::SimplifiedChinese,
        DesktopLocale::TraditionalChinese,
        DesktopLocale::English,
    ] {
        let i18n = I18n::new(locale);
        for theme in [Theme::Light, Theme::Dark] {
            for handoff in [
                StepHandoff::KeepAssignee,
                StepHandoff::Member { member_id: "alice".into() },
                StepHandoff::Agent {
                    agent_id: "worker".into(),
                    instructions: "Review".into(),
                    completion_status_key: None,
                    return_status_key: None,
                    execution: None,
                },
            ] {
                let mut draft = WorkflowDraft::empty();
                let mut status = WorkflowDraftStatus::new("work", "Work", StatusRole::Custom);
                status.set_handoff(handoff.clone());
                draft.statuses.push(status);
                let mut scene = EditorScene::new(
                    build_draft_editor(i18n, &draft, &Default::default()),
                    &mut renderer,
                    760,
                );
                assert!(scene.text_bounds(&renderer, i18n.__("接手方式")).is_some());
                assert!(scene.text_bounds(&renderer, i18n.__("下一步")).is_some());
                assert!(scene.text_bounds(&renderer, i18n.__("状态行为")).is_none());
                assert!(scene.text_bounds(&renderer, i18n.__("添加自定义结果")).is_none());
                assert_eq!(
                    scene.text_bounds(&renderer, i18n.__("工作说明")).is_some(),
                    matches!(handoff, StepHandoff::Agent { .. })
                );
                assert_eq!(
                    scene
                        .container_bounds(&renderer, super::HandoffTarget::Draft(0).id("workflow"))
                        .is_some(),
                    matches!(handoff, StepHandoff::Agent { .. })
                );
                assert!(!scene.capture(&mut renderer, &theme).is_empty());
            }
        }
    }
}

#[tokio::test]
async fn handoff_composer_step_form_keyboard_edits_identity_targets_and_name() {
    use super::{HandoffComposerAction as Action, HandoffTarget, PickerKind};

    let mut renderer = Renderer::new(Font::DEFAULT, 14.0.into(), Some("tiny-skia")).await.unwrap();
    let i18n = I18n::new(DesktopLocale::English);
    let mut draft = WorkflowDraft::empty();
    let mut status = WorkflowDraftStatus::new("work", "", StatusRole::Custom);
    status.set_handoff(HandoffKind::Agent.empty());
    draft.statuses = vec![status, WorkflowDraftStatus::new("done", "Done", StatusRole::Done)];
    draft.identities = vec![HandoffIdentity {
        id: "worker".into(),
        label: "Worker".into(),
        is_agent: true,
        presentation: Default::default(),
    }];
    let target = HandoffTarget::Draft(0);
    for width in [456, 760] {
        for theme in [Theme::Light, Theme::Dark] {
            let mut scene = EditorScene::new(
                build_status_row(i18n, 0, &draft.statuses[0], &draft, &Default::default()),
                &mut renderer,
                width,
            );
            let mode = scene.bounds(&[0, 2, 1]);
            assert!(mode.x + mode.width <= width as f32);
            scene.open_menu(&mut renderer, &theme, mode, "handoff");
            assert!(scene.key(&mut renderer, Key::Named(Named::End), None).is_empty());
            assert!(matches!(
                scene.key(&mut renderer, Key::Named(Named::Enter), None).as_slice(),
                [Message::WorkflowManager(WorkflowManagerMessage::DraftStatusHandoffChanged {
                    index: 0,
                    handoff: StepHandoff::Member { .. }
                })]
            ));
            let identity = scene
                .container_bounds(&renderer, super::HandoffTarget::Draft(0).id("agent"))
                .unwrap();
            scene.ui.operate(&renderer, &mut FocusControl(identity));
            assert!(matches!(
                scene.key(&mut renderer, Key::Named(Named::Enter), None).as_slice(),
                [Message::WorkflowManager(WorkflowManagerMessage::HandoffComposer {
                    target: HandoffTarget::Draft(0),
                    action: Action::OpenPicker(PickerKind::Agent),
                })]
            ));
            let completion = scene.bounds(&[0, 5, 1]);
            scene.open_menu(&mut renderer, &theme, completion, "completion");
            assert!(scene.key(&mut renderer, Key::Named(Named::End), None).is_empty());
            assert!(matches!(scene.key(&mut renderer, Key::Named(Named::Enter), None).as_slice(),
                [Message::WorkflowManager(WorkflowManagerMessage::DraftStatusHandoffChanged { index: 0, handoff: StepHandoff::Agent { completion_status_key: Some(key), .. } })] if key == "done"));
            let label = scene.bounds(&[0, 0, 1]);
            scene.ui.operate(&renderer, &mut FocusControl(label));
            assert!(
                matches!(scene.key(&mut renderer, Key::Character("E".into()), Some("E")).as_slice(),
                [Message::WorkflowManager(WorkflowManagerMessage::DraftStatusLabelChanged { index: 0, label })] if label == "E")
            );
            drop(scene);

            let status = &mut draft.statuses[0];
            let _ = status.composer.as_mut().unwrap().update::<Message>(
                &mut status.handoff,
                target,
                Action::OpenPicker(PickerKind::Agent),
                i18n,
                &draft.identities,
            );
            let mut scene = EditorScene::new(
                build_status_row(i18n, 0, &draft.statuses[0], &draft, &Default::default()),
                &mut renderer,
                width,
            );
            assert!(!scene.capture(&mut renderer, &theme).is_empty());
            assert!(matches!(
                scene.key(&mut renderer, Key::Named(Named::Enter), None).as_slice(),
                [Message::WorkflowManager(WorkflowManagerMessage::HandoffComposer {
                    target: HandoffTarget::Draft(0),
                    action: Action::SelectAgent(id),
                })] if id == "worker"
            ));
            drop(scene);
            let status = &mut draft.statuses[0];
            let _ = status.composer.as_mut().unwrap().update::<Message>(
                &mut status.handoff,
                target,
                Action::CloseContext,
                i18n,
                &draft.identities,
            );
        }
    }
}

#[test]
fn project_preview_stays_selected_after_canceling_or_saving_preset_stage() {
    use super::{WorkflowManagerEffect, WorkflowManagerMessage::*};
    use desktop_task_model::workflow::{default_task_workflow, lifecycle_dto_from_task_workflow};

    let mut registry = TaskWorkflowRegistry::new();
    let mut state = WorkflowManagerState::from_registry(&registry);
    let workflow_id = default_task_workflow().id;
    let workflow = registry.workflow_by_id(workflow_id).unwrap();
    let preset_id = state.workflow_ids().into_iter().find(|id| id.as_str() != workflow_id).unwrap();
    update(&mut state, &mut registry, SelectWorkflow(preset_id.clone()));
    let project_path = "/project";
    let generation = state.begin_project_workflow_load(project_path).unwrap();
    assert!(state.finish_project_workflow(project_path, generation, Ok(None), false));

    let edit = EditCatalogStatus {
        workflow_id: workflow_id.to_string(),
        status_key: workflow.initial_status_key,
        from_project_preview: true,
    };
    update(&mut state, &mut registry, edit.clone());
    assert!(state.draft.is_some());
    update(&mut state, &mut registry, CancelDraft);
    assert!(state.draft.is_none());
    assert!(state.show_project_workflow);
    assert_eq!(state.selected_workflow_id(), Some(preset_id.as_str()));

    update(&mut state, &mut registry, edit);
    update(&mut state, &mut registry, SaveDraft);
    let Some(WorkflowManagerEffect::SaveLifecycle { select_workflow_id, body, .. }) =
        state.take_pending_effect()
    else {
        panic!("expected a preset save");
    };
    assert_eq!(body.workflow.id, workflow_id);
    let workflows = registry
        .all_workflows()
        .into_iter()
        .map(|workflow| lifecycle_dto_from_task_workflow(workflow, true))
        .collect();
    update(
        &mut state,
        &mut registry,
        LifecycleWorkflowSaved { select_workflow_id, result: Ok(workflows) },
    );
    assert!(state.draft.is_none());
    assert!(state.show_project_workflow);
    assert_eq!(state.selected_workflow_id(), Some(preset_id.as_str()));
}

#[test]
fn project_handoff_modal_edits_only_the_open_stage_for_its_project() {
    use super::ProjectWorkflowDrawerEvent::ChangeHandoff;
    use desktop_task_model::workflow::{default_task_workflow, task_workflow_snapshot_for_gateway};

    let mut registry = TaskWorkflowRegistry::new();
    let mut state = WorkflowManagerState::from_registry(&registry);
    let preset = registry.workflow_by_id(default_task_workflow().id).unwrap();
    let mut snapshot = task_workflow_snapshot_for_gateway(&preset);
    let key = preset.initial_status_key.as_str();
    let path = "/project";
    let generation = state.begin_project_workflow_load(path).unwrap();
    assert!(state.finish_project_workflow(path, generation, Ok(Some(snapshot.clone())), false));
    assert!(!state.open_project_handoff_modal("/other".into(), key));
    assert!(state.open_project_handoff_modal(path.into(), key));
    assert_eq!(state.project_handoff_modal_path(), Some(path));
    assert!(state.project_drawer_path().is_none());

    let handoff = StepHandoff::Member { member_id: "member".into() };
    update(
        &mut state,
        &mut registry,
        WorkflowManagerMessage::ProjectDrawer(ChangeHandoff(handoff.clone())),
    );
    assert!(state.take_pending_effect().is_none());
    let edit = state.begin_project_handoff_edit(path).unwrap();
    assert_eq!(edit.status_key, key);
    assert_eq!(edit.handoff, handoff);
    assert_eq!(edit.expected_workflow.as_ref(), Some(&snapshot));
    snapshot.steps.iter_mut().find(|step| step.status_key == key).unwrap().handoff = handoff;
    assert!(state.finish_project_workflow(path, edit.generation, Ok(Some(snapshot)), true));
    assert!(state.project_handoff_modal_path().is_none());
    assert!(state.show_project_workflow);
}

#[test]
fn step_updates_keep_references_and_terminal_handoffs_consistent() {
    let mut registry = TaskWorkflowRegistry::new();
    let mut state = WorkflowManagerState::from_registry(&registry);
    let mut draft = WorkflowDraft::empty();
    draft.initial_status_key = "triage".into();
    draft.statuses = vec![
        WorkflowDraftStatus::new("triage", "Triage", StatusRole::Backlog),
        WorkflowDraftStatus::new("work", "Work", StatusRole::Custom),
    ];
    draft.statuses[1].handoff = StepHandoff::Agent {
        agent_id: "worker".into(),
        instructions: "Review".into(),
        completion_status_key: Some("triage".into()),
        return_status_key: Some("triage".into()),
        execution: None,
    };
    state.draft = Some(draft);
    update(
        &mut state,
        &mut registry,
        WorkflowManagerMessage::DraftStatusKeyChanged { index: 0, key: "ready".into() },
    );
    let draft = state.draft.as_ref().unwrap();
    assert_eq!(draft.initial_status_key, "ready");
    assert!(
        matches!(&draft.statuses[1].handoff, StepHandoff::Agent { completion_status_key: Some(done), return_status_key: Some(back), .. } if done == "ready" && back == "ready")
    );
    update(
        &mut state,
        &mut registry,
        WorkflowManagerMessage::DraftStatusCategoryChanged {
            index: 1,
            category: StatusCategory::Done,
        },
    );
    assert_eq!(state.draft.as_ref().unwrap().statuses[1].handoff, StepHandoff::KeepAssignee);
}

#[tokio::test]
async fn step_member_picker_uses_the_supplied_gateway_identity() {
    use vw_api_transport::DEFAULT_USER_ID;

    let mut renderer = Renderer::new(Font::DEFAULT, 14.0.into(), Some("tiny-skia")).await.unwrap();
    let i18n = I18n::new(DesktopLocale::English);
    let mut draft = WorkflowDraft::empty();
    let mut status = WorkflowDraftStatus::new("triage", "Triage", StatusRole::Backlog);
    status.handoff = StepHandoff::Member { member_id: "unavailable".into() };
    draft.statuses.push(status);
    let mut state = WorkflowManagerState::from_registry(&TaskWorkflowRegistry::new());
    state.draft = Some(draft);
    state.set_handoff_identities(vec![
        HandoffIdentity {
            id: "worker".into(),
            label: "Worker".into(),
            is_agent: true,
            presentation: Default::default(),
        },
        HandoffIdentity {
            id: DEFAULT_USER_ID.into(),
            label: "Local user".into(),
            is_agent: false,
            presentation: Default::default(),
        },
    ]);
    let draft = state.draft.as_ref().unwrap();
    let mut scene = EditorScene::new(
        build_status_row(i18n, 0, &draft.statuses[0], draft, &Default::default()),
        &mut renderer,
        456,
    );
    let member = scene.bounds(&[0, 4, 1]);
    scene.open_menu(&mut renderer, &Theme::Dark, member, "member");
    assert!(scene.key(&mut renderer, Key::Named(Named::End), None).is_empty());
    assert!(matches!(scene.key(&mut renderer, Key::Named(Named::Enter), None).as_slice(),
        [Message::WorkflowManager(WorkflowManagerMessage::DraftStatusHandoffChanged { index: 0, handoff: StepHandoff::Member { member_id } })] if member_id == DEFAULT_USER_ID));
}

#[test]
fn step_library_keeps_four_categories_and_unused_statuses() {
    let mut draft = WorkflowDraft::empty();
    draft.id = "catalog".into();
    draft.label = "Catalog".into();
    draft.statuses = vec![
        WorkflowDraftStatus::new("new", "New", StatusRole::Backlog),
        WorkflowDraftStatus::new("active", "Active", StatusRole::Custom),
        WorkflowDraftStatus::new("done", "Done", StatusRole::Done),
        WorkflowDraftStatus::new("closed", "Closed", StatusRole::Archived),
    ];
    draft.statuses[3].in_workflow = false;
    let workflow = owned_workflow_from_draft(&draft).unwrap();
    assert_eq!(workflow.steps.len(), 3);
    let workflow = desktop_task_model::TaskWorkflow::from(workflow);
    let groups = super::status_catalog(&workflow);
    assert!(groups.iter().all(|(_, rows)| rows.len() == 1));
    let reopened = WorkflowDraft::from_workflow(workflow);
    assert_eq!(reopened.statuses.len(), 4);
    assert!(!reopened.statuses[3].in_workflow);
}

#[tokio::test]
async fn project_handoff_modal_shows_shared_controls() {
    use super::super::ProjectWorkflowDrawerEvent::{ChangeHandoff, Close};
    use super::{HandoffComposerAction as Action, HandoffTarget};
    use desktop_task_model::workflow::{default_task_workflow, task_workflow_snapshot_for_gateway};
    use iced::widget::{Space, button};

    let registry = TaskWorkflowRegistry::new();
    let mut state = WorkflowManagerState::from_registry(&registry);
    let preset = registry.workflow_by_id(default_task_workflow().id).unwrap();
    let mut snapshot = task_workflow_snapshot_for_gateway(&preset);
    let key = preset.initial_status_key.as_str();
    snapshot.steps.iter_mut().find(|step| step.status_key == key).unwrap().handoff =
        worker_handoff("worker", "Review this task");
    let path = "/project";
    let generation = state.begin_project_workflow_load(path).unwrap();
    assert!(state.finish_project_workflow(path, generation, Ok(Some(snapshot)), false));
    assert!(state.open_project_handoff_modal(path.into(), key));
    state.set_handoff_identities(vec![HandoffIdentity {
        id: "worker".into(),
        label: "Worker".into(),
        is_agent: true,
        presentation: Default::default(),
    }]);

    let scope = directory_scope();
    let request = state.begin_handoff_directories(&scope, Some(path)).pop().unwrap();
    assert!(state.finish_handoff_directory(
        &scope,
        Some(path),
        &request,
        Ok(handoff_directory_fixture())
    ));
    let mut renderer = Renderer::new(Font::DEFAULT, 14.0.into(), Some("tiny-skia")).await.unwrap();
    let i18n = I18n::new(DesktopLocale::English);
    fn modal(state: &WorkflowManagerState, i18n: I18n) -> Element<'_, Message> {
        super::with_dialog(
            state,
            i18n,
            None,
            button(Space::new())
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .on_press(Message::CopyCode("underlying form".into()))
                .into(),
            |message| message,
            &Default::default(),
        )
    }
    {
        let mut scene = EditorScene::new(modal(&state, i18n), &mut renderer, 420);
        assert!(scene.text_bounds(&renderer, i18n.__("编辑项目交接")).is_some());
        assert!(scene.text_bounds(&renderer, "Worker").is_some());
        let mode = scene.text_bounds(&renderer, i18n.__("交给智能体")).unwrap().center();
        assert!(scene.click(&mut renderer, mode, mouse::Button::Left).is_empty());
        assert!(matches!(
            scene.key(&mut renderer, Key::Named(Named::Enter), None).as_slice(),
            [Message::None]
        ));
        assert!(scene.click(&mut renderer, mode, mouse::Button::Left).is_empty());
        assert!(scene.key(&mut renderer, Key::Named(Named::End), None).is_empty());
        assert!(matches!(
            scene.key(&mut renderer, Key::Named(Named::Enter), None).as_slice(),
            [Message::WorkflowManager(WorkflowManagerMessage::ProjectDrawer(ChangeHandoff(
                StepHandoff::Member { .. },
            )))]
        ));
        assert!(matches!(
            scene.key(&mut renderer, Key::Named(Named::Escape), None).as_slice(),
            [Message::WorkflowManager(WorkflowManagerMessage::ProjectDrawer(Close))]
        ));
    }
    let workflow_toggle = {
        let mut scene = EditorScene::new(modal(&state, i18n), &mut renderer, 420);
        let workflow_toggle = scene
            .container_bounds(&renderer, HandoffTarget::Project.id("workflow"))
            .unwrap()
            .center();
        assert!(!scene.capture(&mut renderer, &Theme::Light).is_empty());
        let trigger = scene
            .container_bounds(&renderer, HandoffTarget::Project.id("add-reference"))
            .unwrap()
            .center();
        let open = scene.click(&mut renderer, trigger, mouse::Button::Left);
        assert!(
            matches!(
                open.as_slice(),
                [Message::WorkflowManager(WorkflowManagerMessage::HandoffComposer {
                    target: HandoffTarget::Project,
                    action: Action::OpenContext,
                })]
            ),
            "picker trigger {trigger:?} produced {open:?}"
        );
        workflow_toggle
    };
    let _ = state.update_handoff_composer(HandoffTarget::Project, Action::OpenContext, i18n);
    let mut scene = EditorScene::new(modal(&state, i18n), &mut renderer, 420);
    assert!(!scene.capture(&mut renderer, &Theme::Light).is_empty());
    assert!(matches!(
        scene.key(&mut renderer, Key::Named(Named::Escape), None).as_slice(),
        [Message::WorkflowManager(WorkflowManagerMessage::HandoffComposer {
            target: HandoffTarget::Project,
            action: Action::CloseContext,
        })]
    ));
    assert!(matches!(
        scene.click(&mut renderer, workflow_toggle, mouse::Button::Left).as_slice(),
        [Message::WorkflowManager(WorkflowManagerMessage::HandoffComposer {
            target: HandoffTarget::Project,
            action: Action::CloseContext,
        })]
    ));
}

fn handoff_directory_fixture() -> super::HandoffDirectory {
    use super::{HandoffDirectory, HandoffModelAgent, HandoffReference, ReferenceKind};
    use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};

    HandoffDirectory {
        references: [
            (ReferenceKind::Tool, "read", "Read"),
            (ReferenceKind::Tool, "write", "Write"),
            (ReferenceKind::Skill, "review", "Review"),
            (ReferenceKind::Mcp, "mcp-review-search", "Search reviews"),
        ]
        .into_iter()
        .map(|(kind, id, label)| HandoffReference {
            kind,
            id: id.into(),
            label: label.into(),
            description: String::new(),
        })
        .collect(),
        unavailable: Vec::new(),
        models: Some(vec![ProviderModelsSummary {
            id: "cloud".into(),
            name: "Cloud".into(),
            models: vec![ModelSummary {
                id: "team/reasoning".into(),
                name: "Reasoning model".into(),
                enabled: true,
                toolcall: true,
                attachment: false,
                context_limit: 8192,
                detail: serde_json::json!({
                    "api": { "id": "o3", "adapter": "openai-compatible" },
                    "capabilities": {
                        "reasoning": true,
                        "reasoning_options": [{"type": "effort", "values": ["low", "high"]}]
                    }
                }),
            }],
        }]),
        agent: HandoffModelAgent::Native {
            default_model: None,
        },
    }
}

fn directory_scope() -> super::HandoffDirectoryScope {
    super::HandoffDirectoryScope {
        window: None,
        account_generation: 1,
        template_directory: Some("/project".into()),
        gateway: "http://gateway.example".into(),
        tenant: vw_api_transport::TenantScope::new("platform", "company").unwrap(),
        user: vw_api_transport::id::UserId::new("reviewer").unwrap(),
    }
}

fn worker_handoff(agent_id: &str, instructions: &str) -> StepHandoff {
    StepHandoff::Agent {
        agent_id: agent_id.into(),
        instructions: instructions.into(),
        completion_status_key: None,
        return_status_key: None,
        execution: None,
    }
}

#[tokio::test]
async fn handoff_composer_inserts_removes_and_reopens_saved_draft() {
    use super::WorkflowManagerMessage::*;
    use super::{
        HandoffComposerAction as Action, HandoffTarget, PickerKind, ReferenceKind,
        WorkflowManagerEffect,
    };
    use desktop_chat_input::input_panel::execution_model_picker::Action as Model;
    use iced::widget::text_editor::{Action as EditAction, Edit, Motion};

    let mut registry = TaskWorkflowRegistry::new();
    let mut state = WorkflowManagerState::from_registry(&registry);
    update(&mut state, &mut registry, StartNew);
    update(
        &mut state,
        &mut registry,
        DraftIdChanged("review_flow".into()),
    );
    update(
        &mut state,
        &mut registry,
        DraftLabelChanged("Review flow".into()),
    );
    update(
        &mut state,
        &mut registry,
        AddDraftStatus(WorkflowDraftStatus::new(
            "review",
            "Review",
            StatusRole::Custom,
        )),
    );
    update(
        &mut state,
        &mut registry,
        AddDraftStatus(WorkflowDraftStatus::new("done", "Done", StatusRole::Done)),
    );
    update(&mut state, &mut registry, SelectDraftStep(0));
    update(
        &mut state,
        &mut registry,
        DraftStatusHandoffChanged {
            index: 0,
            handoff: worker_handoff("worker", "Review task"),
        },
    );
    let target = HandoffTarget::Draft(0);
    let scope = directory_scope();
    let request = state.begin_handoff_directories(&scope, None).pop().unwrap();
    assert!(state.finish_handoff_directory(
        &scope,
        None,
        &request,
        Ok(handoff_directory_fixture())
    ));
    let i18n = I18n::new(DesktopLocale::English);
    let mut renderer = Renderer::new(Font::DEFAULT, 14.0.into(), Some("tiny-skia"))
        .await
        .unwrap();
    let open = {
        let draft = state.draft.as_ref().unwrap();
        let mut scene = EditorScene::new(
            build_status_row(i18n, 0, &draft.statuses[0], draft, &Default::default()),
            &mut renderer,
            420,
        );
        let trigger =
            scene.container_bounds(&renderer, target.id("add-reference")).unwrap().center();
        scene.click(&mut renderer, trigger, mouse::Button::Left)
    };
    let [
        Message::WorkflowManager(HandoffComposer {
            action: Action::OpenContext,
            ..
        }),
    ] = open.as_slice()
    else {
        panic!("expected reference picker open, got {open:?}")
    };
    let _ = state.update_handoff_composer(target, Action::OpenContext, i18n);
    let _ = state.update_handoff_composer(
        target,
        Action::SelectCategory(PickerKind::Reference(ReferenceKind::Tool)),
        i18n,
    );
    for key in [Named::ArrowDown, Named::Enter, Named::Escape] {
        let messages = {
            let draft = state.draft.as_ref().unwrap();
            let mut scene = EditorScene::new(
                build_status_row(i18n, 0, &draft.statuses[0], draft, &Default::default()),
                &mut renderer,
                420,
            );
            assert!(!scene.capture(&mut renderer, &Theme::Dark).is_empty());
            scene.key(&mut renderer, Key::Named(key), None)
        };
        let [Message::WorkflowManager(HandoffComposer { action, .. })] = messages.as_slice() else {
            panic!("expected one picker action for {key:?}, got {messages:?}")
        };
        let _ = state.update_handoff_composer(target, action.clone(), i18n);
    }

    let handoff = &state.draft.as_ref().unwrap().statuses[0].handoff;
    let StepHandoff::Agent {
        instructions,
        execution: Some(options),
        ..
    } = handoff
    else {
        panic!("missing selection: {handoff:?}")
    };
    assert_eq!(options.tool_ids.as_deref(), Some(&["write".to_owned()][..]));
    assert!(instructions.contains("[[tool:write]]"));

    for action in [
        Action::Edit(EditAction::Move(Motion::DocumentEnd)),
        Action::Edit(EditAction::Edit(Edit::Backspace)),
        Action::Toggle(ReferenceKind::Skill, "review".into()),
        Action::Toggle(ReferenceKind::Mcp, "mcp-review-search".into()),
        Action::Toggle(ReferenceKind::Mcp, "mcp-review-search".into()),
        Action::Workflow(true),
        Action::Model(Model::Model {
            provider_id: "cloud".into(),
            model: "team/reasoning".into(),
        }),
        Action::Model(Model::Reasoning(Some(
            vw_api_chat_identity::ReasoningEffortDto::High,
        ))),
    ] {
        let _ = state.update_handoff_composer(target, action, i18n);
    }
    update(&mut state, &mut registry, SaveDraft);
    let Some(WorkflowManagerEffect::SaveLifecycle { body, .. }) = state.take_pending_effect()
    else {
        panic!("expected workflow save: {:?}", state.feedback())
    };
    let saved = body.workflow.steps[0].handoff.clone();
    let StepHandoff::Agent {
        instructions,
        execution: Some(options),
        ..
    } = &saved
    else {
        panic!("expected saved options")
    };
    assert!(instructions.starts_with("Review task"));
    assert!(instructions.contains("[[skill:review]]"));
    assert!(!instructions.contains("[[mcp:mcp-review-search]]"));
    assert_eq!(options.tool_ids, Some(Vec::new()));
    assert_eq!(options.skill_ids, Some(vec!["review".into()]));
    assert_eq!(options.mcp_tool_ids, Some(Vec::new()));
    assert!(options.workflow_enabled);
    assert_eq!(options.model.as_deref(), Some("cloud/team/reasoning"));
    assert_eq!(
        options.reasoning_effort,
        Some(vw_api_chat_identity::ReasoningEffortDto::High)
    );

    let owned = owned_workflow_from_draft(state.draft.as_ref().unwrap()).unwrap();
    let dto = lifecycle_workflow_dto_from_owned_workflow(owned);
    super::apply_lifecycle_workflow_cache(&mut state, vec![dto], Some("review_flow".into()))
        .unwrap();
    update(&mut state, &mut registry, CancelDraft);
    let mut registry = super::registry_from_runtime();
    update(&mut state, &mut registry, StartEditSelected);
    assert_eq!(state.draft.as_ref().unwrap().statuses[0].handoff, saved);
    let request = state.begin_handoff_directories(&scope, None).pop().unwrap();
    let mut directory = handoff_directory_fixture();
    directory
        .references
        .retain(|reference| reference.kind != ReferenceKind::Skill);
    assert!(state.finish_handoff_directory(&scope, None, &request, Ok(directory)));
    let adjust = {
        let draft = state.draft.as_ref().unwrap();
        let mut scene = EditorScene::new(
            build_status_row(i18n, 0, &draft.statuses[0], draft, &Default::default()),
            &mut renderer,
            420,
        );
        assert!(scene.text_bounds(&renderer, i18n.__("已选工具与技能")).is_some());
        let label = format!("review · {}", i18n.__("不可用"));
        let summary = desktop_chat_input::input_panel::panel::selected_context_summary(
            i18n,
            &[],
            &[label],
            &[],
        )
        .unwrap();
        let card = scene.text_bounds(&renderer, &summary).unwrap().center();
        scene.click(&mut renderer, card, mouse::Button::Left)
    };
    let [
        Message::WorkflowManager(HandoffComposer {
            action: Action::OpenPicker(PickerKind::Reference(ReferenceKind::Skill)),
            ..
        }),
    ] = adjust.as_slice()
    else {
        panic!("expected the summary to open the skills picker, got {adjust:?}")
    };
    let _ = state.update_handoff_composer(
        target,
        Action::OpenPicker(PickerKind::Reference(ReferenceKind::Skill)),
        i18n,
    );
    let remove = {
        let draft = state.draft.as_ref().unwrap();
        let mut scene = EditorScene::new(
            build_status_row(i18n, 0, &draft.statuses[0], draft, &Default::default()),
            &mut renderer,
            420,
        );
        assert!(!scene.capture(&mut renderer, &Theme::Light).is_empty());
        scene.key(&mut renderer, Key::Named(Named::Enter), None)
    };
    let [Message::WorkflowManager(HandoffComposer { action, .. })] = remove.as_slice() else {
        panic!("expected removable reference, got {remove:?}")
    };
    let _ = state.update_handoff_composer(target, action.clone(), i18n);
    let StepHandoff::Agent { instructions, execution: Some(options), .. } =
        &state.draft.as_ref().unwrap().statuses[0].handoff
    else {
        panic!("expected edited handoff options")
    };
    assert_eq!(options.model.as_deref(), Some("cloud/team/reasoning"));
    assert_eq!(options.reasoning_effort, Some(vw_api_chat_identity::ReasoningEffortDto::High));
    assert!(options.workflow_enabled);
    assert_eq!(options.skill_ids, Some(Vec::new()));
    assert!(!instructions.contains("[[skill:review]]"));
    let _ = state.update_handoff_composer(target, Action::Workflow(false), i18n);
    update(&mut state, &mut registry, CancelDraft);
    update(&mut state, &mut registry, StartEditSelected);
    assert_eq!(state.draft.as_ref().unwrap().statuses[0].handoff, saved);
    let _ = state.update_handoff_composer(target, Action::ClearReferences, i18n);
    let StepHandoff::Agent { instructions, execution: Some(options), .. } =
        &state.draft.as_ref().unwrap().statuses[0].handoff
    else {
        panic!("expected clearing references to preserve execution settings")
    };
    assert_eq!(options.skill_ids, Some(Vec::new()));
    assert_eq!(options.model.as_deref(), Some("cloud/team/reasoning"));
    assert!(options.workflow_enabled);
    assert!(!instructions.contains("[[skill:review]]"));
}

#[test]
fn project_handoff_modal_reopens_config_and_rejects_stale_directory() {
    use super::{HandoffComposerAction as Action, HandoffTarget, ReferenceKind};
    use super::{ProjectWorkflowDrawerEvent::ChangeHandoff, WorkflowManagerMessage::ProjectDrawer};
    use desktop_task_model::workflow::{default_task_workflow, task_workflow_snapshot_for_gateway};
    use iced::widget::text_editor::{Action as EditAction, Edit, Motion};
    use std::sync::Arc;

    let mut registry = TaskWorkflowRegistry::new();
    let mut state = WorkflowManagerState::from_registry(&registry);
    let preset = registry.workflow_by_id(default_task_workflow().id).unwrap();
    let mut snapshot = task_workflow_snapshot_for_gateway(&preset);
    let key = preset.initial_status_key.as_str();
    snapshot
        .steps
        .iter_mut()
        .find(|step| step.status_key == key)
        .unwrap()
        .handoff = worker_handoff("worker", "Review task");
    let scope = directory_scope();
    let path = "/project";
    let generation = state.begin_project_workflow_load(path).unwrap();
    assert!(state.finish_project_workflow(path, generation, Ok(Some(snapshot.clone())), false));
    state.open_project_drawer(path.into());
    update(
        &mut state,
        &mut registry,
        WorkflowManagerMessage::ProjectDrawer(super::ProjectWorkflowDrawerEvent::EditStep(Some(
            key.into(),
        ))),
    );
    let first = state
        .begin_handoff_directories(&scope, Some(path))
        .pop()
        .unwrap();
    assert!(!state.finish_handoff_directory(
        &scope,
        Some("/other"),
        &first,
        Ok(handoff_directory_fixture()),
    ));
    let mut other_scope = scope.clone();
    other_scope.tenant = vw_api_transport::TenantScope::new("platform", "other").unwrap();
    assert!(!state.finish_handoff_directory(
        &other_scope,
        Some(path),
        &first,
        Ok(handoff_directory_fixture()),
    ));
    update(
        &mut state,
        &mut registry,
        ProjectDrawer(ChangeHandoff(worker_handoff("other-worker", "Review task"))),
    );
    let second = state
        .begin_handoff_directories(&scope, Some(path))
        .pop()
        .unwrap();
    assert!(!state.finish_handoff_directory(
        &scope,
        Some(path),
        &first,
        Ok(handoff_directory_fixture())
    ));
    assert!(state.finish_handoff_directory(
        &scope,
        Some(path),
        &second,
        Ok(handoff_directory_fixture())
    ));

    let i18n = I18n::new(DesktopLocale::English);
    for action in [
        Action::Edit(EditAction::Move(Motion::DocumentEnd)),
        Action::Edit(EditAction::Edit(Edit::Paste(Arc::new(
            "\nSubmit a report".into(),
        )))),
        Action::Toggle(ReferenceKind::Mcp, "mcp-review-search".into()),
        Action::Workflow(true),
    ] {
        let _ = state.update_handoff_composer(HandoffTarget::Project, action, i18n);
    }
    let save = state.begin_project_handoff_edit(path).unwrap();
    assert_eq!(save.status_key, key);
    assert_eq!(save.expected_workflow, Some(snapshot.clone()));
    snapshot
        .steps
        .iter_mut()
        .find(|step| step.status_key == key)
        .unwrap()
        .handoff = save.handoff.clone();
    assert!(state.finish_project_workflow(path, save.generation, Ok(Some(snapshot)), true));
    state.open_project_drawer(path.into());
    update(
        &mut state,
        &mut registry,
        WorkflowManagerMessage::ProjectDrawer(super::ProjectWorkflowDrawerEvent::EditStep(Some(
            key.into(),
        ))),
    );
    let reopened = state
        .project_drawer
        .as_ref()
        .unwrap()
        .step
        .as_ref()
        .unwrap();
    assert_eq!(reopened.handoff, save.handoff);
    assert!(!state.finish_handoff_directory(
        &scope,
        Some(path),
        &second,
        Ok(handoff_directory_fixture())
    ));
    assert!(state.begin_project_handoff_edit(path).is_none());
}

mod native_handoffs {
    use super::*;
    use super::super::{HandoffComposerAction as Action, HandoffTarget, HandoffModelAgent};
    use desktop_chat_input::input_panel::execution_model_picker::{Action as Model, NativeAction, NativeReply};
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
    use vw_api_acp_model::native_options::*;

    fn catalog(fast: bool) -> AcpNativeResponse {
        AcpNativeResponse::Catalog(AcpNativeCatalog {
            backend: "codex".into(),
            options: vec![AcpNativeOption {
                address: AcpNativeAddress::Config("fast".into()),
                category: Some("speed".into()),
                name: "Fast".into(),
                description: None,
                kind: AcpNativeKind::Boolean,
                current: Some(AcpNativeValue::Boolean(fast)),
                state: AcpNativeState::Confirmed,
                read_only: None,
            }],
        })
    }

    fn configure(state: &mut WorkflowManagerState, path: Option<&str>) {
        let scope = directory_scope();
        let request = state.begin_handoff_directories(&scope, path).pop().unwrap();
        let mut directory = handoff_directory_fixture();
        directory.models = None;
        directory.agent = HandoffModelAgent::Acp {
            backend: "codex".into(),
            sources: Some(vec![AcpModelSourceCapability::Supported {
                source: AcpModelSource::CliLocal,
            }]),
        };
        assert!(state.finish_handoff_directory(&scope, path, &request, Ok(directory)));
    }

    fn act(state: &mut WorkflowManagerState, target: HandoffTarget, action: Action) {
        let _ = state.update_handoff_composer(target, action, I18n::new(Default::default()));
    }

    fn reply(state: &mut WorkflowManagerState, target: HandoffTarget, fast: bool) -> NativeReply {
        let (request, backend, picker) = state.handoff_native_picker(target).unwrap();
        let pending = picker.take_native_request().unwrap();
        NativeReply {
            scope: request.native_scope(backend),
            generation: pending.generation,
            response: catalog(fast),
        }
    }

    fn select(state: &mut WorkflowManagerState, target: HandoffTarget, fast: bool) -> NativeReply {
        act(state, target, Action::Model(Model::Open));
        act(state, target, Action::Model(Model::Source(AcpModelSource::CliLocal)));
        let initial = reply(state, target, !fast);
        act(state, target, Action::NativeLoaded(initial));
        let entry = AcpNativeEntry {
            address: AcpNativeAddress::Config("fast".into()),
            value: AcpNativeValue::Boolean(fast),
        };
        act(state, target, Action::Model(Model::Native(NativeAction::Select(entry))));
        reply(state, target, fast)
    }

    fn assert_fast(handoff: &StepHandoff, fast: bool) {
        let StepHandoff::Agent { execution: Some(options), .. } = handoff else { panic!() };
        assert_eq!(options.acp_model_source, Some(AcpModelSource::CliLocal));
        assert_eq!(options.model, None);
        assert_eq!(options.reasoning_effort, None);
        let selection = options.acp_native_selection.as_ref().unwrap();
        assert_eq!(selection.values[0].value, AcpNativeValue::Boolean(fast));
    }

    #[test]
    fn acp_native_22_steps_confirm_save_reopen_and_cancel() {
        let mut registry = TaskWorkflowRegistry::new();
        let mut state = WorkflowManagerState::from_registry(&registry);
        let mut draft = WorkflowDraft::empty();
        draft.id = "native_steps".into();
        draft.label = "Native".into();
        draft.statuses = vec![
            WorkflowDraftStatus::new("triage", "Triage", StatusRole::Backlog),
            WorkflowDraftStatus::new("work", "Work", StatusRole::Custom),
            WorkflowDraftStatus::new("done", "Done", StatusRole::Done),
        ];
        for step in &mut draft.statuses[..2] {
            step.set_handoff(worker_handoff("worker", "Review"));
        }
        state.draft = Some(draft);
        for index in 0..2 {
            update(&mut state, &mut registry, WorkflowManagerMessage::SelectDraftStep(index));
            configure(&mut state, None);
            let target = HandoffTarget::Draft(index);
            let pending = select(&mut state, target, index == 0);
            assert!(!state.draft.as_ref().unwrap().can_save_models());
            act(&mut state, target, Action::NativeLoaded(pending));
            act(&mut state, target, Action::Model(Model::Close));
        }
        update(&mut state, &mut registry, WorkflowManagerMessage::SaveDraft);
        let Some(super::super::WorkflowManagerEffect::SaveLifecycle { body, .. }) = state.take_pending_effect()
        else { panic!("expected save") };
        let dto: super::super::TaskLifecycleWorkflowDto =
            serde_json::from_value(serde_json::to_value(&body.workflow).unwrap()).unwrap();
        assert_fast(&dto.steps[0].handoff, true);
        assert_fast(&dto.steps[1].handoff, false);
        let saved = owned_workflow_from_draft(state.draft.as_ref().unwrap()).unwrap();
        state.draft = Some(WorkflowDraft::from_workflow(saved.into()));
        state.lifecycles_loading = false;
        let target = HandoffTarget::Draft(0);
        configure(&mut state, None);
        act(&mut state, target, Action::Model(Model::Open));
        let mut stale = reply(&mut state, target, true);
        stale.response = AcpNativeResponse::NoCapability;
        act(&mut state, target, Action::NativeLoaded(stale));
        assert!(!state.draft.as_ref().unwrap().statuses[0].model_ready());
        act(&mut state, target, Action::Model(Model::Native(NativeAction::Retry)));
        let confirmed = reply(&mut state, target, true);
        act(&mut state, target, Action::NativeLoaded(confirmed));
        assert!(state.draft.as_ref().unwrap().statuses[0].model_ready());
        act(&mut state, target, Action::Model(Model::Native(NativeAction::Reset)));
        let late = reply(&mut state, target, false);
        act(&mut state, target, Action::Model(Model::Close));
        act(&mut state, target, Action::NativeLoaded(late));
        assert_fast(&state.draft.as_ref().unwrap().statuses[0].handoff, true);
        update(&mut state, &mut registry, WorkflowManagerMessage::DraftStatusHandoffChanged {
            index: 0, handoff: StepHandoff::Member { member_id: "alice".into() },
        });
        assert!(state.draft.as_ref().unwrap().statuses[0].composer.is_none());
        assert_fast(&state.draft.as_ref().unwrap().statuses[1].handoff, false);
    }

    #[test]
    fn acp_native_22_switch_source_and_terminal_clear_only_model_settings() {
        let mut registry = TaskWorkflowRegistry::new();
        let mut state = WorkflowManagerState::from_registry(&registry);
        let mut draft = WorkflowDraft::empty();
        let mut step = WorkflowDraftStatus::new("work", "Work", StatusRole::Custom);
        step.set_handoff(worker_handoff("worker", "Review"));
        draft.add_step(step);
        state.draft = Some(draft);
        let scope = directory_scope();
        let request = state.begin_handoff_directories(&scope, None).pop().unwrap();
        let mut directory = handoff_directory_fixture();
        directory.agent = HandoffModelAgent::Acp {
            backend: "codex".into(),
            sources: Some([AcpModelSource::CliLocal, AcpModelSource::SessionModel]
                .into_iter().map(|source| AcpModelSourceCapability::Supported { source }).collect()),
        };
        assert!(state.finish_handoff_directory(&scope, None, &request, Ok(directory)));
        let target = HandoffTarget::Draft(0);
        let pending = select(&mut state, target, true);
        act(&mut state, target, Action::NativeLoaded(pending));
        act(&mut state, target, Action::Workflow(true));
        act(&mut state, target, Action::Model(Model::Source(AcpModelSource::SessionModel)));
        act(&mut state, target, Action::Model(Model::Model {
            provider_id: "cloud".into(), model: "team/reasoning".into(),
        }));
        let StepHandoff::Agent { execution: Some(options), .. } =
            &state.draft.as_ref().unwrap().statuses[0].handoff else { panic!() };
        assert!(options.acp_native_selection.is_none());
        assert_eq!(options.model.as_deref(), Some("cloud/team/reasoning"));
        assert!(options.workflow_enabled);
        update(&mut state, &mut registry, WorkflowManagerMessage::DraftStatusCategoryChanged {
            index: 0, category: StatusCategory::Done,
        });
        let step = &state.draft.as_ref().unwrap().statuses[0];
        assert_eq!(step.handoff, StepHandoff::KeepAssignee);
        assert!(step.composer.is_none());
    }

    #[test]
    fn acp_native_22_projects_reject_previous_scope_and_keep_template() {
        use desktop_task_model::workflow::{default_task_workflow, task_workflow_snapshot_for_gateway};
        let registry = TaskWorkflowRegistry::new();
        let mut state = WorkflowManagerState::from_registry(&registry);
        let preset = registry.workflow_by_id(default_task_workflow().id).unwrap();
        let mut snapshot = task_workflow_snapshot_for_gateway(&preset);
        let key = preset.initial_status_key.as_str();
        snapshot.steps.iter_mut().find(|s| s.status_key == key).unwrap().handoff =
            worker_handoff("worker", "Review");
        let target = HandoffTarget::Project;
        let mut previous: Option<NativeReply> = None;
        for path in ["/one", "/two"] {
            let generation = state.begin_project_workflow_load(path).unwrap();
            assert!(state.finish_project_workflow(path, generation, Ok(Some(snapshot.clone())), false));
            assert!(state.open_project_handoff_modal(path.into(), key));
            configure(&mut state, Some(path));
            let pending = select(&mut state, target, path == "/one");
            if let Some(mut old) = previous {
                old.generation = pending.generation;
                act(&mut state, target, Action::NativeLoaded(old));
                assert!(state.begin_project_handoff_edit(path).is_none());
            }
            previous = Some(pending.clone());
            act(&mut state, target, Action::NativeLoaded(pending));
            let edit = state.begin_project_handoff_edit(path).unwrap();
            assert_fast(&edit.handoff, path == "/one");
            assert_eq!(edit.expected_workflow.as_ref(), Some(&snapshot));
            state.close_project_drawer();
        }
    }
}
