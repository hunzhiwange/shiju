use crate::state::ProjectWorktreeInventory;
use vw_api_project::ProjectDto;
fn project(id: &str) -> ProjectDto {
    serde_json::from_value(serde_json::json!({
        "id":id,"name":format!("中文项目-{id}"),"directory":format!("/项目/{id}"),
        "display_path":format!("/项目/{id}"),"status":"ready","created_at_ms":1,"updated_at_ms":2,
        "git":{"is_repo":true,"has_uncommitted_changes":false}
    }))
    .unwrap()
}
fn group(id: &str) -> ProjectWorktreeInventory {
    ProjectWorktreeInventory { project: project(id), items: vec![], git_items: vec![], error: None }
}
fn item(id: &str) -> vw_api_worktree::ManagedWorktreeDto {
    serde_json::from_value(serde_json::json!({
        "worktree":{"id":"checkout", "project_id":id,"name":"现有工作树", "branch":"feature",
            "directory":"/工作树/很长的中文路径用于验证换行和字形整形/原目录", "status":"ready", "created_at_ms":1,"updated_at_ms":2},
        "title":"中文聊天标题，用于检查很长的动态文本是否安全渲染", "sessions":[],"protection_reasons":[], "recovered_from":null
    })).unwrap()
}

fn managed_app() -> super::Fixture {
    let mut app = super::Fixture {
        project_path: Some("/项目/same".into()),
        ..Default::default()
    };
    app.worktree_settings.managed.inventory = Some(group("same"));
    app.worktree_settings.managed.inventory.as_mut().unwrap().items = vec![item("same")];
    app
}
#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn worktree_managed_ui_renders_long_chinese_and_errors_in_both_themes() {
    use desktop_i18n::I18n;
    use iced::advanced::{
        clipboard,
        renderer::{Headless, Style},
    };
    use iced::{Font, Renderer, Size, Theme, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};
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
    let mut app = managed_app();
    app.worktree_settings.managed.inventory.as_mut().unwrap().error = Some("网关返回错误，请刷新重试。".into());
    for theme in [Theme::Light, Theme::Dark] {
        let size = Size::new(640.0, 700.0);
        let mut ui = UserInterface::build(
            crate::project_worktrees::managed::view(
                &app.worktree_settings.managed,
                I18n::new(app.desktop_locale),
                true,
            ),
            size,
            Cache::new(),
            &mut renderer,
        );
        ui.update(
            &[],
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
        ui.draw(
            &mut renderer,
            &theme,
            &Style { text_color: theme.palette().text },
            mouse::Cursor::Unavailable,
        );
        let pixels = renderer.screenshot(Size::new(640, 700), 1.0, theme.palette().background);
        assert_eq!(pixels.len(), 640 * 700 * 4);
        if let Some(root) = std::env::var_os("SHIJU_MANAGED_WORKTREE_SCREENSHOTS") {
            std::fs::create_dir_all(&root).unwrap();
            image::save_buffer(
                std::path::PathBuf::from(root).join(format!("managed-{theme:?}.png")),
                &pixels,
                640,
                700,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn worktree_inventory_loads_only_selected_project_and_keeps_git_rows_on_metadata_failure() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint =
        gateway_endpoint::GatewayEndpoint::new("127.0.0.1", listener.local_addr().unwrap().port());
    let client = vw_gateway_client::GatewayClient::new(endpoint).unwrap();
    let server = std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let mut requests = Vec::new();
        let selected = project("p50");
        let exchanges = [
            ("POST /v1/projects/resolve ", 200, serde_json::json!({"project":selected})),
            ("GET /v1/projects/p50/worktrees ", 200, serde_json::json!({"items":[item("p50").worktree]})),
            ("GET /v1/projects/p50/managed-worktrees ", 500, serde_json::json!({"error":"fixture failure"})),
        ];
        for (expected, status, body) in exchanges {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(10))
                    }
                    Err(e) => panic!("missing {expected}: {e}"),
                }
            };
            // Accepted sockets can inherit the listener's nonblocking mode on macOS.
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let mut header = Vec::new();
            while !header.ends_with(b"\r\n\r\n") {
                let mut b = [0];
                stream.read_exact(&mut b).unwrap();
                header.push(b[0]);
            }
            let header = String::from_utf8(header).unwrap();
            assert!(header.starts_with(&expected), "{header}");
            let length = header.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().unwrap())
            }).unwrap_or_default();
            let mut request_body = vec![0; length];
            stream.read_exact(&mut request_body).unwrap();
            if expected.starts_with("POST ") {
                let request: vw_api_project::ResolveProjectRequest =
                    serde_json::from_slice(&request_body).unwrap();
                assert_eq!(request.directory, "/项目/p50");
            }
            requests.push(header);
            let body = body.to_string();
            write!(stream,"HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
        requests
    });
    let group = crate::managed::load_project(&client, "/项目/p50".into()).await.unwrap();
    assert_eq!(group.project.id.as_ref(), "p50");
    assert_eq!(group.git_items.len(), 1);
    assert!(group.error.is_some());
    assert_eq!(server.join().unwrap().len(), 3);
}

#[test]
fn worktree_managed_ui_deduplicates_and_preserves_session_on_failure() {
    use crate::messages::ManagedMessage as Event;
    let mut app = managed_app();
    let identity = super::identity(&app);
    let navigation = app.navigation_generation;
    update(&mut app, Event::Open { project: "same".into(), worktree: "checkout".into() });
    let pending = app.worktree_settings.managed.opening.clone();
    assert!(pending.is_some());
    update(&mut app, Event::Open { project: "other".into(), worktree: "another".into() });
    assert_eq!(app.worktree_settings.managed.opening, pending);
    update(
        &mut app,
        Event::Prepared {
            identity,
            navigation,
            target: pending.unwrap(),
            result: Err("网关不可达".into()),
        },
    );
    assert!(
        !app.effects.iter().any(|effect| matches!(effect, crate::lifecycle::Effect::Open { .. }))
    );
    assert_eq!(app.project_path.as_deref(), Some("/项目/same"));
    assert!(app.worktree_settings.managed.opening.is_none());
    assert_eq!(app.worktree_settings.managed.error.as_deref(), Some("网关不可达"));
}
#[test]
fn worktree_managed_ui_rejects_stale_refresh_and_navigation() {
    use crate::messages::ManagedMessage as Event;
    let mut app = managed_app();
    let identity = super::identity(&app);
    update(&mut app, Event::Refresh);
    let old = app.worktree_settings.managed.generation;
    update(&mut app, Event::Refresh);
    update(
        &mut app,
        Event::Loaded { identity: identity.clone(), generation: old, result: Ok(group("old")) },
    );
    assert!(app.worktree_settings.managed.inventory.is_some());
    assert!(app.worktree_settings.managed.loading);
    let generation = app.worktree_settings.managed.generation;
    update(
        &mut app,
        Event::Loaded {
            identity: identity.clone(), generation, result: Err("刷新失败".into())
        },
    );
    assert!(!app.worktree_settings.managed.loading);
    assert!(app.worktree_settings.managed.inventory.is_some());
    update(&mut app, Event::Refresh);
    let generation = app.worktree_settings.managed.generation;
    let mut inventory = group("same");
    inventory.items = vec![item("same")];
    update(
        &mut app,
        Event::Loaded { identity: identity.clone(), generation, result: Ok(inventory) },
    );
    let navigation = app.navigation_generation;
    update(&mut app, Event::Open { project: "same".into(), worktree: "checkout".into() });
    app.navigation_generation += 1;
    update(
        &mut app,
        Event::Prepared {
            identity,
            navigation,
            target: ("same".into(), "checkout".into()),
            result: Ok((project("same"), "/工作树/旧响应".into())),
        },
    );
    assert!(
        !app.effects.iter().any(|effect| matches!(effect, crate::lifecycle::Effect::Open { .. }))
    );
}
#[test]
fn worktree_managed_ui_preflight_is_scoped_and_never_deletes() {
    use crate::messages::ManagedMessage as Event;
    use vw_api_worktree::{WorktreeDeletionPreflight, WorktreeProtectionReason};
    let mut app = managed_app();
    let identity = super::identity(&app);
    app.worktree_settings.managed.inventory.as_mut().unwrap().items[0].protection_reasons =
        vec![WorktreeProtectionReason::Pinned];
    update(&mut app, Event::Preflight { project: "same".into(), worktree: "checkout".into() });
    assert!(app.worktree_settings.managed.preflight_target.is_none());
    app.worktree_settings.managed.inventory.as_mut().unwrap().items[0].protection_reasons.clear();
    update(&mut app, Event::Preflight { project: "same".into(), worktree: "checkout".into() });
    let generation = app.worktree_settings.managed.generation;
    update(
        &mut app,
        Event::PreflightLoaded {
            identity,
            generation,
            target: ("same".into(), "checkout".into()),
            result: Ok(WorktreeDeletionPreflight {
                fingerprint: "only-a-preflight".into(),
                expires_at_ms: u64::MAX,
                confirmation_required: true,
                has_changes: true,
                has_ignored_files: true,
                protection_reasons: vec![],
            }),
        },
    );
    assert!(app.worktree_settings.managed.preflight.is_some());
    assert_eq!(app.worktree_settings.managed.inventory.as_mut().unwrap().items.len(), 1);
    assert!(
        !app.effects.iter().any(|effect| matches!(effect, crate::lifecycle::Effect::Open { .. }))
    );
}

fn update(app: &mut super::Fixture, event: crate::messages::ManagedMessage) {
    let current = super::identity(app);
    let _ = crate::managed::update(
        &mut app.worktree_settings,
        event,
        current,
        app.navigation_generation,
        Err("fixture unavailable".into()),
        &mut app.effects,
    );
}
