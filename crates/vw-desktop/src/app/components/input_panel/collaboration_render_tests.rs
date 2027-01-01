use crate::app::cli_workbench::tests::collaboration_render_tests::frames::{Scene, isolated};
use crate::app::{
    App, Message, Screen,
    message::{ChatMessage, chat},
    subagents,
};
use config_ui::DesktopLocale;
use desktop_session::message::chat::input::popovers::{MentionCatalog, MentionEvent};
use iced::keyboard::key::{Code, Named, Physical};
use iced::{Event, Length, Theme, advanced::input_method, keyboard, mouse, widget::text_editor};
use serde_json::json;

fn key(named: Named, code: Code) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(named),
        modified_key: keyboard::Key::Named(named),
        physical_key: Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

fn apply(app: &mut App, mut messages: Vec<Message>) {
    assert_eq!(messages.len(), 1);
    let _ = app.update(messages.pop().unwrap());
}

fn paste(app: &mut App, text: &str) {
    let _ = chat::update(
        app,
        ChatMessage::InputEditorAction(text_editor::Action::Edit(text_editor::Edit::Paste(
            std::sync::Arc::new(text.into()),
        ))),
    );
}

#[tokio::test]
async fn collab_41_ime_candidate_and_multiline_tag() {
    isolated(module_path!(), "collab_41_ime_candidate_and_multiline_tag", async |mut r| {
        let mut app = App::new().0;
        app.main_window_id = Some(iced::window::Id::unique());
        app.general_settings.desktop_locale = DesktopLocale::TraditionalChinese;
        app.navigation_tabs.project_path = Some("/workspace".into());
        app.current_session_runtime_mut().open_draft("/workspace".into(), "/workspace/tree".into());
        paste(&mut app, "第一行 🧭\n讓@");
        let request = app.input_suggestions.mentions.as_ref().unwrap().0.clone();
        let agent = vw_api_session::CollaborationAgent {
            key: "review-x".into(),
            display_name: "審查員".into(),
            runtime: "native".into(),
            effective_model: Some("fixture".into()),
            model_source: vw_api_session::CollaborationModelSource::Default,
            unavailable_reason: None,
        };
        let _ = chat::update(
            &mut app,
            ChatMessage::Mention(MentionEvent::Loaded(request, MentionCatalog::Ready(vec![agent]))),
        );
        let id = app.session_state.input_editor_id.clone();
        fn panel(app: &App) -> iced::Element<'_, Message> {
            iced::widget::container(super::super::view_for_width(app, 480.))
                .align_bottom(Length::Fill)
                .into()
        }
        let mut scene = Scene::new(panel(&app), &mut r, 480, 600, 1.5);
        let g = scene.geometry(&r, Some(id.clone()));
        assert!(g.controls.iter().any(|(i, _, f)| *f && i.as_ref() == Some(&id)));
        let candidate = scene.draw(&mut r, &Theme::Dark, "zh-TW-candidates");
        assert!(scene.geometry(&r, None).labels.iter().any(|(s, _)| s.contains("review-x")));
        let preedit = Event::InputMethod(input_method::Event::Preedit("shen".into(), None));
        assert!(
            scene
                .send(
                    &mut r,
                    &[preedit, key(Named::Enter, Code::Enter)],
                    mouse::Cursor::Unavailable
                )
                .is_empty()
        );
        let commit = scene.send(
            &mut r,
            &[Event::InputMethod(input_method::Event::Commit("審".into()))],
            mouse::Cursor::Unavailable,
        );
        drop(scene);
        apply(&mut app, commit);
        assert_eq!(
            app.current_session_runtime_ref().unwrap().input_editor.text(),
            "第一行 🧭\n讓@審"
        );
        let mut scene = Scene::new(panel(&app), &mut r, 480, 600, 1.5);
        scene.geometry(&r, Some(id.clone()));
        let choose = scene.send(&mut r, &[key(Named::Tab, Code::Tab)], mouse::Cursor::Unavailable);
        drop(scene);
        apply(&mut app, choose);
        use desktop_chat_input::input_panel::workbench_task_shortcut::{
            CONFIRM_ID, FIRST_MODE_ID, FIXED_MODEL_ID,
        };
        for control in [FIRST_MODE_ID, FIXED_MODEL_ID, CONFIRM_ID] {
            assert!(app.current_session_runtime().collaboration.mentions().is_empty());
            let mut scene = Scene::new(panel(&app), &mut r, 480, 600, 1.5);
            let target = iced::widget::Id::new(control);
            let geometry = scene.geometry(&r, None);
            let point = geometry
                .controls
                .iter()
                .find(|(id, _, _)| id.as_ref() == Some(&target))
                .unwrap()
                .1
                .center();
            let messages = scene.click(&mut r, point);
            drop(scene);
            apply(&mut app, messages);
        }
        assert!(!app.input_suggestions.show_file_search);
        let runtime = app.current_session_runtime_ref().unwrap();
        assert_eq!(runtime.collaboration.mentions()[0].key, "review-x");
        let pos = runtime.input_editor.cursor().position;
        assert_eq!((pos.line, pos.column), (1, "讓@審查員".len()));
        let mut scene = Scene::new(panel(&app), &mut r, 480, 600, 1.5);
        let g = scene.geometry(&r, Some(id.clone()));
        assert!(candidate != scene.draw(&mut r, &Theme::Dark, "zh-TW-tag"));
        assert!(matches!(
            scene
                .send(&mut r, &[key(Named::Enter, Code::Enter)], mouse::Cursor::Unavailable)
                .as_slice(),
            [Message::Chat(__inner)]
         if matches!(__inner.as_ref(), ChatMessage::SendPressed)));
        // Second line, just inside the shaped label following 讓@.
        let bounds = g.controls.iter().find(|(i, _, _)| i.as_ref() == Some(&id)).unwrap().1;
        let select = scene.click(&mut r, iced::Point::new(bounds.x + 54., bounds.y + 49.));
        drop(scene);
        apply(&mut app, select);
        assert_eq!(
            app.current_session_runtime_ref().unwrap().collaboration.selection_chars(),
            11..11
        );
        let mut scene = Scene::new(panel(&app), &mut r, 480, 600, 1.5);
        scene.geometry(&r, Some(id));
        let remove = scene.send(
            &mut r,
            &[key(Named::Backspace, Code::Backspace)],
            mouse::Cursor::Unavailable,
        );
        drop(scene);
        apply(&mut app, remove);
        let runtime = app.current_session_runtime_ref().unwrap();
        assert_eq!(runtime.input_editor.text(), "第一行 🧭\n讓");
        assert!(runtime.collaboration.mentions().is_empty());
        paste(&mut app, "@審查員");
        let runtime = app.current_session_runtime_ref().unwrap();
        assert!(runtime.collaboration.mentions().is_empty());
        assert_eq!(runtime.input_editor.text(), "第一行 🧭\n讓@審查員");
        assert!(
            runtime.request_lifecycle.queue.is_empty() && !runtime.request_lifecycle.is_requesting
        );
    })
    .await;
}

fn graph_app(phase: &str, status: &str, locale: DesktopLocale) -> Box<App> {
    let mut app = Box::new(App::new().0);
    app.general_settings.desktop_locale = locale;
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/fixture".into());
    app.session_state.active_session_id = Some("parent".into());
    app.chat_view.chat.push(session_ui_types::ChatMessage {
        role: session_ui_types::ChatRole::User,
        content: "review".into(),
        model: None,
        think_timing: vec![],
        processing_timing: None,
    });
    app.chat_view.chat_message_ids.push(Some("turn".into()));
    let mut attempts = Vec::new();
    for step in ["review", "revise", "implement", "verify"] {
        let dependencies = attempts
            .last()
            .map(|n: &serde_json::Value| json!({"step_id":n["step_id"],"attempt":1,"version":1}))
            .into_iter()
            .collect::<Vec<_>>();
        attempts.push(json!({
            "step_id":step,"phase":step,"attempt":1,"version":1,"dependencies":dependencies,
            "agent_key":if step=="review"{"Astra審查員🧭LongUnbrokenDisplayNameForLayout"}else{"Neon"},
            "status":if step==phase{status}else{"succeeded"},"summary":format!("{step} · 公開摘要"),
            "evidence_refs":[],"actions":["view_details"],"awaiting_approval":step=="implement" && phase==step && status=="running"
        }));
        if step == phase {
            break;
        }
    }
    let snapshot:vw_api_session::CollaborationSnapshot=serde_json::from_value(json!({
        "parent_session_id":"parent","parent_message_id":"turn","request_id":"request",
        "run_id":"run","seq":8,"plan_version":1,"created_at_ms":1,"updated_at_ms":8,
        "status":status,"summary":"fixture","actions":if status=="running"{vec!["stop"]}else{vec![]},
        "attempts":attempts
    })).unwrap();
    assert!(app.get_session_runtime_mut("parent").collaboration_cards.merge(
        "parent",
        snapshot.into(),
        true
    ));
    app
}

#[tokio::test]
async fn collab_41_chat_graph_phases_hit_and_focus() {
    isolated(module_path!(), "collab_41_chat_graph_phases_hit_and_focus", async |mut r| {
        for (width, theme, locale, scale, tag) in [
            (360, Theme::Dark, DesktopLocale::SimplifiedChinese, 1.5, "zh-CN-narrow"),
            (920, Theme::Light, DesktopLocale::English, 1., "en-wide"),
            (360, Theme::Light, DesktopLocale::TraditionalChinese, 1., "zh-TW-narrow"),
            (920, Theme::Dark, DesktopLocale::English, 1.5, "en-wide-dark"),
        ] {
            let mut last = None;
            for (phase, status, count) in [
                ("review", "running", 1),
                ("revise", "running", 2),
                ("implement", "running", 3),
                ("implement", "blocked", 3),
                ("verify", "succeeded", 4),
            ] {
                let mut app = graph_app(phase, status, locale);
                let mut scene = Scene::new(
                    subagents::collaboration::card(&app, 0).unwrap(),
                    &mut r,
                    width,
                    850,
                    scale,
                );
                let pixels = scene.draw(&mut r, &theme, &format!("{tag}-{phase}-{status}"));
                if let Some(old) = last.replace(pixels) {
                    assert!(old != *last.as_ref().unwrap());
                }
                let g = scene.geometry(&r, None);
                assert_eq!(g.controls.len(), count + usize::from(status == "running"));
                for (i, (_, b, _)) in g.controls.iter().enumerate() {
                    assert!(
                        b.x > 0.
                            && b.x + b.width <= width as f32 + 0.01
                            && b.y >= 0.
                            && b.y + b.height <= 850.
                    );
                    assert!(g.controls[..i].iter().all(|(_, a, _)| a.intersection(b).is_none()));
                }
                if count >= 2 {
                    let a = g.controls[0].1;
                    let b = g.controls[1].1;
                    let p = if width == 360 {
                        assert!(b.y >= a.y + a.height + 20.);
                        iced::Point::new(a.center_x(), b.y - 7.)
                    } else {
                        assert!(b.x >= a.x + a.width + 20.);
                        iced::Point::new(b.x - 8., a.y + 16.)
                    };
                    let stride = (width as f32 * scale) as usize;
                    let data = last.as_ref().unwrap();
                    let at = |x: f32, y: f32| {
                        let i = ((y * scale) as usize * stride + (x * scale) as usize) * 4;
                        &data[i..i + 4]
                    };
                    assert_ne!(at(p.x, p.y), at(0., 0.), "missing connector");
                    assert!(scene.click(&mut r, p).is_empty());
                }
                let detail = scene.click(&mut r, g.controls[0].1.center());
                assert!(scene.geometry(&r, None).controls[0].2);
                let stop = (status == "running")
                    .then(|| scene.click(&mut r, g.controls.last().unwrap().1.center()));
                drop(scene);
                apply(&mut app, detail);
                assert_eq!(
                    app.current_session_runtime_ref().unwrap().collaboration_cards.rows["turn"]
                        .report
                        .as_deref(),
                    Some("review · 公開摘要")
                );
                if let Some(stop) = stop {
                    apply(&mut app, stop);
                    assert!(
                        app.current_session_runtime_ref().unwrap().collaboration_cards.rows["turn"]
                            .stopping
                    );
                }
            }
        }
    })
    .await;
}

#[tokio::test]
async fn collab_41_approval_blocks_background() {
    use desktop_chat_view::modals::permission_modal::{Event as Permission, with_permission_modal};
    isolated(module_path!(), "collab_41_approval_blocks_background", async |mut r| {
        let request = gateway_interaction::PendingPermissionRequestDto {
            id: "permission".into(),
            session_id: "fixture-child".into(),
            permission: "shell".into(),
            patterns: vec![],
            metadata: Default::default(),
            always: vec![],
            tool: None,
        };
        let base = || {
            iced::widget::button("background")
                .width(Length::Fill)
                .height(Length::Fill)
                .on_press(Message::Chat(Box::new(ChatMessage::SendPressed)))
                .into()
        };
        let modal = with_permission_modal(
            Some(&request),
            &[],
            DesktopLocale::SimplifiedChinese,
            None,
            |event| {
                Message::Chat(Box::new(match event {
                    Permission::PermissionApproveOnce => ChatMessage::PermissionApproveOnce,
                    Permission::PermissionReject => ChatMessage::PermissionReject,
                    Permission::PermissionSelectRequest(id) => {
                        ChatMessage::PermissionSelectRequest(id)
                    }
                    Permission::PermissionApproveAlways => ChatMessage::PermissionApproveAlways,
                    Permission::PermissionApproveAllAlways => {
                        ChatMessage::PermissionApproveAllAlways
                    }
                }))
            },
            base(),
        );
        let mut scene = Scene::new(modal, &mut r, 900, 720, 1.);
        let covered = scene.draw(&mut r, &Theme::Light, "approval");
        let point = scene.geometry(&r, None).label("仅此一次").center();
        assert!(matches!(
            scene.click(&mut r, point).as_slice(),
            [Message::Chat(__inner)]
         if matches!(__inner.as_ref(), ChatMessage::PermissionApproveOnce)));
        let mut underlying = Scene::new(base(), &mut r, 900, 720, 1.);
        assert!(covered != underlying.draw(&mut r, &Theme::Light, "approval-background"));
        assert!(matches!(
            underlying.click(&mut r, point).as_slice(),
            [Message::Chat(__inner)]
         if matches!(__inner.as_ref(), ChatMessage::SendPressed)));
    })
    .await;
}
