use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use vw_gateway_client::media::{MediaModel, MediaModels, MediaSubmit};

#[test]
fn picked_edit_image_survives_project_path_resolution_and_sends_with_other_files() {
    let mut app = App::new().0;
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path().canonicalize().unwrap();
    let image = root.join("reference.png");
    image::RgbaImage::new(2, 2).save(&image).unwrap();
    let image = image.to_str().unwrap().to_owned();
    let document = root.join("notes.md").to_str().unwrap().to_owned();
    app.session_state.active_session_id = Some("edit-image-picker".into());
    app.navigation_tabs.project_path = None;
    app.session_state.files.push(document.clone());
    let runtime = app.current_session_runtime_mut();
    runtime.model = "chat-provider/chat-model".into();
    runtime.input_editor = iced::widget::text_editor::Content::with_text("换背景");
    app.session_state.input_popovers.set_media_shortcuts(true);
    let _ = app.update(message(Event::ModelPicked {
        operation: MediaOperation::ImageEdit,
        selection: None,
    }));
    let picked = Event::EditImageFilePicked {
        epoch: app.media_jobs.epoch,
        navigation: app.session_state.session_view_cache.navigation_generation,
        session: app.session_state.active_session_id.clone(),
        path: Some(image.clone()),
    };
    app.navigation_tabs.project_path = Some(root.to_str().unwrap().to_owned());
    let _ = app.update(message(picked));
    assert_eq!(local_edit_images(&app.session_state.files).next(), Some((1, image.as_str())));

    let _ = app.update(Message::Chat(Box::new(ChatMessage::SendPressed)));
    let runtime = app.current_session_runtime_ref().unwrap();
    let request = runtime.request_lifecycle.active_agent_request.as_ref().unwrap();
    assert!(request.query.contains(&format!("[IMAGE:{image}]")));
    assert!(request.query.contains(&format!("[DOCUMENT:{document}]")));
}

#[test]
fn unreadable_edit_image_reports_the_picker_error() {
    let mut app = App::new().0;
    let workspace = tempfile::tempdir().unwrap();
    let missing = workspace.path().join("missing.png");
    let _ = attach_edit_image(&mut app, missing.to_str().unwrap().to_owned());
    assert!(app.session_state.files.is_empty());
    let toast = app.toast_state.active_toast.as_ref().unwrap();
    assert!(toast.message.contains("读取失败"));
}

#[test]
fn editing_media_asset_keeps_the_draft_and_scopes_the_reference_to_its_session() {
    use desktop_session::message::chat::{
        request::ChatSendBehavior,
        send_input::{SendInputEffect, prepare_send_input},
    };

    let mut app = App::new().0;
    app.session_state.active_session_id = Some("image-edit-session".into());
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("把背景换成海边");
    let key = SessionKey::active(&app).unwrap();
    let operation = MediaOperation::ImageGenerate;
    let id = MediaJobId::new_v4();
    let image = asset("image/png");
    let mut entry = JobEntry::new(JobRef { id, operation });
    assert!(entry.accept(
        &key.query(),
        snapshot(
            &key.query(),
            id,
            operation,
            MediaJobState::Succeeded {
                result: MediaResult { text: None, assets: vec![image.clone()] },
            },
        ),
    ));
    let thumbnail = iced::widget::image::Handle::from_path("generated-preview.png");
    entry.previews.insert(image.id.clone(), thumbnail.clone());
    session_mut(&mut app, &key).unwrap().jobs.insert(id, entry);

    let _ = update(&mut app, Event::EditImage(key.clone(), id, image.id.clone()));
    let edit = image_edit_draft(&app).unwrap();
    assert_eq!(edit.asset_id, image.id);
    let Some((chat_image_preview::Source::Gateway { job_id, .. }, Some(reference_preview))) =
        image_edit_preview(&app, edit)
    else {
        panic!("expected the result thumbnail in the edit draft");
    };
    assert_eq!(job_id, id);
    assert_eq!(reference_preview.id(), thumbnail.id());
    let _ = update(&mut app, Event::ClearImageEdit);
    assert!(image_edit_draft(&app).is_none());
    assert_eq!(app.current_session_runtime().input_editor.text().trim(), "把背景换成海边");

    app.session_state.active_session_id = Some("another-session".into());
    let _ = update(&mut app, Event::EditImage(key.clone(), id, image.id.clone()));
    assert!(image_edit_draft(&app).is_none());
    app.session_state.active_session_id = Some(key.session_id.clone());
    let _ = update(&mut app, Event::EditImage(key, id, image.id.clone()));
    let effect = prepare_send_input(
        app.current_session_runtime_mut(),
        &mut vec![],
        None,
        None,
        false,
        ChatSendBehavior::Guide,
        1,
    );
    let SendInputEffect::Send(item) = effect else { panic!("expected image edit turn") };
    let MediaModelChoice::EditImage(edit) = item.media_model.unwrap().selection else {
        panic!("expected a scoped image reference");
    };
    assert_eq!(edit.asset_id, image.id);
    assert_eq!(item.query, "把背景换成海边");
    assert_eq!(item.send_behavior, ChatSendBehavior::Queue);
    assert!(image_edit_draft(&app).is_none());
}

#[test]
fn media_shortcut_picker_keeps_the_conversation_model_selector_available() {
    use desktop_chat_input::input_panel::media_shortcuts::MediaModelCatalog;
    use desktop_session::message::chat::{
        request::ChatSendBehavior,
        send_input::{SendInputEffect, prepare_send_input},
    };

    let mut app = App::new().0;
    app.session_state.active_session_id = Some("media-picker-session".into());
    app.session_state.input_popovers.set_media_shortcuts(true);
    let runtime = app.current_session_runtime_mut();
    runtime.model = "chat-provider/chat-model".into();
    runtime.input_editor = iced::widget::text_editor::Content::with_text("保留这段草稿");

    let operation = MediaOperation::VideoGenerate;
    let _ = update(&mut app, Event::ModelPicked { operation, selection: None });
    assert_eq!(draft_operation(&app), Some(operation));
    assert!(!app.session_state.input_popovers.media_shortcuts);
    let _ = app.update(Message::View(Box::new(crate::app::message::ViewMessage::ToggleModelPopover)));
    assert!(app.popover_visibility.model);
    assert!(app.media_jobs.picker.is_none());
    app.session_state.input_popovers.set_media_shortcuts(true);
    let _ = update(&mut app, Event::OpenModelPicker(operation));
    let key = app.media_jobs.picker.as_ref().unwrap().key.clone();
    let video = MediaModel {
        deployment_id: "custom:video".into(),
        model_id: "video-model".into(),
        display_name: "Video Model".into(),
        operations: vec![operation],
    };
    let image = MediaModel {
        deployment_id: "shiju:image".into(),
        model_id: "image-model".into(),
        display_name: "Image Model".into(),
        operations: vec![MediaOperation::ImageGenerate],
    };
    let _ = update(
        &mut app,
        Event::ModelPickerLoaded(key, Ok(MediaModels { models: vec![image, video.clone()] })),
    );
    let MediaModelCatalog::Ready(models) =
        model_picker(&app).unwrap().catalog
    else {
        panic!("expected filtered media models");
    };
    assert_eq!(models, [video.clone()]);

    let selection = MediaModelSelection {
        operation,
        deployment_id: video.deployment_id,
        model_id: video.model_id,
    };
    let _ = update(&mut app, Event::ModelPicked { operation, selection: Some(selection.clone()) });
    assert!(app.popover_visibility.model);
    assert!(model_picker(&app).is_none());
    let runtime = app.current_session_runtime_mut();
    assert!(runtime.input_editor.text().contains("保留这段草稿"));
    let prompt = &runtime.pending_media_model.as_ref().unwrap().prompt;
    runtime.input_editor = iced::widget::text_editor::Content::with_text(&format!("{prompt} 一只狗"));
    let effect =
        prepare_send_input(runtime, &mut vec![], None, None, false, ChatSendBehavior::Guide, 1);
    let SendInputEffect::Send(item) = effect else {
        panic!("expected a normal chat request");
    };
    assert_eq!(item.send_behavior, ChatSendBehavior::Queue);
    assert_eq!(item.query, "一只狗");
    assert_eq!(item.model.as_deref(), Some("chat-provider/chat-model"));
    assert_eq!(item.media_model.unwrap().selection, MediaModelChoice::Selected(selection));
    assert!(runtime.pending_media_model.is_none());
}

#[test]
fn additional_media_shortcuts_use_their_catalog_model_and_draft_prompt() {
    let mut app = App::new().0;
    app.general_settings.desktop_locale = config_ui::DesktopLocale::SimplifiedChinese;
    app.session_state.active_session_id = Some("media-shortcuts-session".into());
    app.current_session_runtime_mut().model = "chat-provider/chat-model".into();

    for (operation, prompt) in [
        (MediaOperation::SpeechSynthesize, "请把下面这段文字合成为语音："),
        (MediaOperation::VideoUnderstand, "请分析我提供的视频："),
        (MediaOperation::AudioTranscribe, "请转写我提供的音频或视频："),
    ] {
        app.session_state.input_popovers.set_media_shortcuts(true);
        let _ = update(&mut app, Event::OpenModelPicker(operation));
        let picker = app.media_jobs.picker.as_ref().unwrap();
        assert_eq!(picker.operation, operation);
        let key = picker.key.clone();
        let model = MediaModel {
            deployment_id: "custom:media".into(),
            model_id: "media-model".into(),
            display_name: "Media Model".into(),
            operations: vec![operation],
        };
        let selection = MediaModelSelection {
            operation,
            deployment_id: model.deployment_id.clone(),
            model_id: model.model_id.clone(),
        };
        let _ = update(
            &mut app,
            Event::ModelPickerLoaded(key, Ok(MediaModels { models: vec![model] })),
        );
        assert_eq!(selection.validate(), Ok(()));
        app.popover_visibility.model = true;
        let _ =
            update(&mut app, Event::ModelPicked { operation, selection: Some(selection.clone()) });

        let runtime = app.current_session_runtime();
        assert!(app.popover_visibility.model);
        assert_eq!(app.chat_model_for_send(&runtime).as_deref(), Some("chat-provider/chat-model"));
        assert_eq!(runtime.input_editor.text().trim_end(), prompt);
        assert_eq!(
            runtime.pending_media_model.as_ref().unwrap().selection,
            MediaModelChoice::Selected(selection)
        );
    }
}

#[test]
fn media_job_ui_restores_scoped_results_and_never_regresses_a_canceled_job() {
    let folder = tempfile::tempdir().unwrap();
    let a = scope("session-a");
    let b = scope("session-b");
    let id = MediaJobId::new_v4();
    let index = folder.path().join("identity").join(&a.session_id);
    let other = folder.path().join("identity").join(&b.session_id);
    let reference = JobRef { id, operation: MediaOperation::VideoGenerate };
    remember_job(&index, reference).unwrap();
    assert_eq!(read_job_refs(&index).unwrap(), [reference]);
    assert!(read_job_refs(&other).unwrap().is_empty());

    let mut entry = JobEntry::new(reference);
    let running = snapshot(
        &a,
        id,
        reference.operation,
        MediaJobState::Running { progress_percent: Some(45) },
    );
    assert!(!entry.accept(&b, running.clone()));
    assert!(entry.accept(&a, running.clone()));
    assert!(entry.accept(&a, MediaJob { state: MediaJobState::Canceled, ..running.clone() }));
    assert!(!entry.accept(&a, running));
    assert_eq!(entry.snapshot.unwrap().state, MediaJobState::Canceled);
}

#[test]
fn opening_media_location_and_playback_share_the_same_pending_download() {
    let mut entry = JobEntry::new(JobRef {
        id: MediaJobId::new_v4(),
        operation: MediaOperation::VideoGenerate,
    });
    entry.asset_busy.insert(("clip".into(), AssetAction::Reveal));
    assert!(entry.asset_action_busy("clip", AssetAction::Play));
    assert!(entry.asset_action_busy("clip", AssetAction::Reveal));
    assert!(!entry.asset_action_busy("clip", AssetAction::Save));
    assert!(!entry.asset_action_busy("other", AssetAction::Play));
}

#[test]
fn completed_generation_and_edit_jobs_queue_thumbnails_automatically() {
    for operation in [MediaOperation::ImageGenerate, MediaOperation::ImageEdit] {
        assert_automatic_thumbnail(operation);
    }
}

fn assert_automatic_thumbnail(operation: MediaOperation) {
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("automatic-preview".into());
    let key = SessionKey::active(&app).unwrap();
    let id = MediaJobId::new_v4();
    session_mut(&mut app, &key).unwrap().jobs.insert(id, JobEntry::new(JobRef { id, operation }));

    let image = asset("image/png");
    let mut video = asset("video/mp4");
    video.id = "video".into();
    let job = snapshot(
        &key.query(),
        id,
        operation,
        MediaJobState::Succeeded {
            result: MediaResult { text: None, assets: vec![image.clone(), video] },
        },
    );
    let _ = updated(&mut app, key.clone(), id, false, Ok(job));
    let entry = session_mut(&mut app, &key).unwrap().jobs.get_mut(&id).unwrap();
    assert_eq!(entry.preview_pending, HashSet::from([image.id.clone()]));
    assert!(entry.queue_thumbnails().is_empty());

    let handle = iced::widget::image::Handle::from_path("preview.png");
    let _ = update(
        &mut app,
        Event::ThumbnailReady {
            key: key.clone(),
            id,
            asset: image.clone(),
            thumbnail: Some(handle.clone()),
        },
    );
    let entry = session_mut(&mut app, &key).unwrap().jobs.get_mut(&id).unwrap();
    assert_eq!(entry.previews.get(&image.id).map(|image| image.id()), Some(handle.id()));
    assert!(entry.preview_pending.is_empty());
    assert!(entry.queue_thumbnails().is_empty());
}

#[test]
fn media_job_ui_projects_image_preview_playback_save_and_text() {
    for (mime, primary, extension) in [
        ("image/png", AssetAction::Preview, "png"),
        ("audio/mpeg", AssetAction::Play, "mp3"),
        ("video/mp4", AssetAction::Play, "mp4"),
    ] {
        let asset = asset(mime);
        assert_eq!(asset_actions(&asset), [primary, AssetAction::Save, AssetAction::Reveal]);
        assert_eq!(asset_extension(&asset.mime), extension);
    }
    for operation in [
        MediaOperation::ImageUnderstand,
        MediaOperation::VideoUnderstand,
        MediaOperation::AudioTranscribe,
    ] {
        let reference = JobRef { id: MediaJobId::new_v4(), operation };
        let request_scope = scope("result-session");
        let mut entry = JobEntry::new(reference);
        assert!(entry.accept(
            &request_scope,
            snapshot(
                &request_scope,
                reference.id,
                operation,
                MediaJobState::Succeeded {
                    result: MediaResult { text: Some("返回的文本".into()), assets: vec![] },
                }
            )
        ));
        assert_eq!(entry.result().unwrap().text.as_deref(), Some("返回的文本"));
    }
}

#[tokio::test]
async fn media_job_ui_fixture_transports_identity_and_scopes_submit_progress_cancel_and_output() {
    let request_scope = scope("fixture-session");
    let id = MediaJobId::new_v4();
    let completed = MediaJobId::new_v4();
    let operation = MediaOperation::VideoGenerate;
    let output = asset("video/mp4");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let session = request_scope.clone();
    let media = output.clone();
    let server = std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let job_path = |id| format!("/api/media/jobs/{id}?session_id=fixture-session");
        let catalog = |operation, model_id: &str| {
            serde_json::to_vec(&MediaModels {
                models: vec![MediaModel {
                    deployment_id: "direct".into(),
                    model_id: model_id.into(),
                    display_name: model_id.into(),
                    operations: vec![operation],
                }],
            })
            .unwrap()
        };
        let responses = [
            (
                "GET",
                "/v1/provider/media-models?directory=fixture-session-dir&operation=speech_synthesize".into(),
                "application/json",
                catalog(MediaOperation::SpeechSynthesize, "speech"),
            ),
            (
                "GET",
                "/v1/provider/media-models?directory=fixture-project&operation=image_understand".into(),
                "application/json",
                catalog(MediaOperation::ImageUnderstand, "vision"),
            ),
            (
                "GET",
                "/api/media/models?session_id=fixture-session".into(),
                "application/json",
                catalog(operation, "video"),
            ),
            (
                "POST",
                "/api/media/jobs".into(),
                "application/json",
                serde_json::to_vec(&snapshot(&session, id, operation, MediaJobState::Submitted))
                    .unwrap(),
            ),
            (
                "GET",
                job_path(id),
                "application/json",
                serde_json::to_vec(&snapshot(
                    &session,
                    id,
                    operation,
                    MediaJobState::Running { progress_percent: Some(40) },
                ))
                .unwrap(),
            ),
            (
                "DELETE",
                job_path(id),
                "application/json",
                serde_json::to_vec(&snapshot(&session, id, operation, MediaJobState::Canceled))
                    .unwrap(),
            ),
            (
                "GET",
                job_path(completed),
                "application/json",
                serde_json::to_vec(&snapshot(
                    &session,
                    completed,
                    operation,
                    MediaJobState::Succeeded {
                        result: MediaResult { text: None, assets: vec![media] },
                    },
                ))
                .unwrap(),
            ),
            (
                "GET",
                format!("/api/media/jobs/{completed}/assets/output?session_id=fixture-session"),
                "video/mp4",
                b"clip".to_vec(),
            ),
        ];
        for (method, path, mime, response) in responses {
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(error) => panic!("fixture accept failed: {error}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(line.trim_end(), format!("{method} {path} HTTP/1.1"));
            let mut headers = String::new();
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                assert!(!line.is_empty());
                if line == "\r\n" {
                    break;
                }
                headers.push_str(&line.to_ascii_lowercase());
            }
            if path.starts_with("/v1/provider/media-models?") {
                assert!(!headers.contains("authorization:"));
            } else {
                assert!(headers.contains("authorization: bearer fixture-key\r\n"));
                assert!(headers.contains("x-company-id: fixture-company\r\n"));
                assert!(headers.contains("x-user-id: fixture-user\r\n"));
            }
            if method == "POST" {
                let len = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .unwrap()
                    .trim()
                    .parse()
                    .unwrap();
                let mut bytes = vec![0; len];
                reader.read_exact(&mut bytes).unwrap();
                let request: MediaSubmit = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(
                    (
                        request.session_id,
                        request.request_id,
                        request.deployment_id,
                        request.model_id
                    ),
                    ("fixture-session".into(), id, "direct".into(), "video".into())
                );
            }
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", response.len()).unwrap();
            socket.write_all(&response).unwrap();
        }
    });
    let key = PickerKey {
        epoch: 0,
        generation: 0,
        navigation: 0,
        session_id: Some(request_scope.session_id.clone()),
        project_path: None,
    };
    let local =
        GatewayEndpoint::new("127.0.0.1", port).with_auth(gateway_endpoint::GatewayAuth::default());
    let anonymous_speech = load_model_catalog(
        local.clone(),
        MediaOperation::SpeechSynthesize,
        key.clone(),
        None,
        Some("fixture-session-dir".into()),
    )
    .await
    .unwrap();
    assert_eq!(anonymous_speech.models[0].model_id, "speech");
    let project_key =
        PickerKey { session_id: None, project_path: Some("fixture-project".into()), ..key.clone() };
    let anonymous_vision = load_model_catalog(
        local.clone(),
        MediaOperation::ImageUnderstand,
        project_key,
        Some("fixture-project-id".into()),
        Some("fixture-project".into()),
    )
    .await
    .unwrap();
    assert_eq!(anonymous_vision.models[0].model_id, "vision");

    let identity = local
        .with_auth(gateway_endpoint::GatewayAuth { skey: Some("fixture-key".into()) })
        .with_tenant_scope(
            vw_api_transport::id::TenantScope::new("fixture-platform", "fixture-company").unwrap(),
        )
        .with_user_id(vw_api_transport::id::UserId::new("fixture-user").unwrap());
    let models = load_model_catalog(identity.clone(), operation, key, None, None).await.unwrap();
    let client = GatewayClient::new(identity).unwrap();
    let mut entry = JobEntry::new(JobRef { id, operation });
    let model = &models.models[0];
    let request = MediaSubmit {
        request_id: id,
        session_id: request_scope.session_id.clone(),
        operation,
        deployment_id: model.deployment_id.clone(),
        model_id: model.model_id.clone(),
        text: Some("Moonlight".into()),
        inputs: vec![],
    };
    let folder = tempfile::tempdir().unwrap();
    let index = folder.path().join("media-ref-index");
    let reference = JobRef { id, operation };
    assert!(entry.accept(&request_scope, client.media_submit(&request).await.unwrap()));
    remember_job(&index, reference).unwrap();
    assert_eq!(read_job_refs(&index).unwrap(), [reference]);
    assert!(entry.accept(
        &request_scope,
        request_update(&client, &request_scope, reference, false).await.unwrap()
    ));
    assert_eq!(
        entry.snapshot.as_ref().unwrap().state,
        MediaJobState::Running { progress_percent: Some(40) }
    );
    assert!(entry.accept(
        &request_scope,
        request_update(&client, &request_scope, reference, true).await.unwrap()
    ));
    assert_eq!(entry.snapshot.unwrap().state, MediaJobState::Canceled);
    let job = request_update(&client, &request_scope, JobRef { id: completed, operation }, false)
        .await
        .unwrap();
    let MediaJobState::Succeeded { result } = job.state else { panic!("expected result") };
    assert_eq!(result.assets, [output.clone()]);
    let file = download_asset(&client, &request_scope, completed, &output, None).await.unwrap();
    assert_eq!(std::fs::read(file.path()).unwrap(), b"clip");
    server.join().unwrap();
}

fn scope(session_id: &str) -> MediaSessionQuery {
    MediaSessionQuery { session_id: session_id.into() }
}

fn snapshot(
    scope: &MediaSessionQuery,
    id: MediaJobId,
    operation: MediaOperation,
    state: MediaJobState,
) -> MediaJob {
    MediaJob {
        id,
        operation,
        session_id: scope.session_id.clone(),
        created_at_ms: 1,
        updated_at_ms: 2,
        state,
    }
}

fn asset(mime: &str) -> MediaAsset {
    let source = if mime.starts_with("image/") {
        MediaAssetSource::Image { image_id: "a".repeat(64) }
    } else {
        MediaAssetSource::Stream
    };
    MediaAsset {
        id: "output".into(),
        mime: mime.into(),
        byte_len: 4,
        width: None,
        height: None,
        duration_ms: None,
        source,
    }
}
