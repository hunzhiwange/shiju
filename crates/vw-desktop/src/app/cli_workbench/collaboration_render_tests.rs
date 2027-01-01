use super::*;
use collaboration::{Action as Edit, Source};
use config_ui::DesktopLocale;
use iced::{Element, Length, Theme};
use serde_json::json;

pub(in crate::app) mod frames {
    use crate::app::Message;
    use config_ui::GatewayClientSystemSettingsConfig;
    use iced::advanced::{
        clipboard,
        renderer::{Headless, Style},
        widget::{
            Id, Operation,
            operation::{Focusable, Scrollable},
        },
    };
    use iced::{Element, Event, Font, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};

    // Require proof that the exact child actually reached the drawing assertions.
    pub async fn isolated(module: &str, test: &str, body: impl AsyncFnOnce(Renderer)) {
        const OUT: &str = "SHIJU_COLLAB_41_CHILD_FRAMES";
        if std::env::var_os(OUT).is_some() {
            assert_eq!(crate::app::config::gateway_client_endpoint().normalized_host(), "[");
            {
                let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
                for font in crate::fonts::load_all() {
                    fonts.load_font(font);
                }
            }
            let renderer =
                Renderer::new(Font::with_name("Noto Sans CJK SC"), 14.0.into(), Some("tiny-skia"))
                    .await
                    .unwrap();
            body(renderer).await;
            println!("completed {test}");
            return;
        }
        let home = tempfile::tempdir().unwrap();
        let frames = tempfile::Builder::new().prefix("collab-41-").tempdir().unwrap();
        let gateway = GatewayClientSystemSettingsConfig {
            host: "[".into(),
            servers: vec![],
            ..Default::default()
        };
        std::fs::write(
            home.path().join("gateway-client-bootstrap.json"),
            serde_json::to_vec(&gateway).unwrap(),
        )
        .unwrap();
        let (_, module) = module.split_once("::").unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("{module}::{test}"), "--nocapture", "--test-threads=1"])
            .env(OUT, frames.path())
            .env("HOME", home.path())
            .env("VIBEWINDOW_CONFIG_DIR", home.path())
            .env("VIBEWINDOW_WORKSPACE", home.path())
            .current_dir(home.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let path = frames.keep();
        println!("{}\n{}", path.display(), stdout);
        assert!(
            output.status.success()
                && stdout.contains(&format!("completed {test}"))
                && std::fs::read_dir(path).unwrap().count() >= 2,
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[derive(Default)]
    pub struct Geometry {
        pub labels: Vec<(String, Rectangle)>,
        pub controls: Vec<(Option<Id>, Rectangle, bool)>,
        pub scrolls: Vec<(Rectangle, Rectangle, Vector)>,
        focus: Option<Id>,
    }
    impl Operation for Geometry {
        fn traverse(&mut self, f: &mut dyn FnMut(&mut dyn Operation)) {
            f(self)
        }
        fn text(&mut self, _: Option<&Id>, bounds: Rectangle, value: &str) {
            self.labels.push((value.into(), bounds));
        }
        fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
            if self.focus.is_some() && self.focus.as_ref() == id {
                state.focus();
            }
            self.controls.push((id.cloned(), bounds, state.is_focused()));
        }
        fn scrollable(
            &mut self,
            _: Option<&Id>,
            bounds: Rectangle,
            content: Rectangle,
            translation: Vector,
            _: &mut dyn Scrollable,
        ) {
            self.scrolls.push((bounds, content, translation));
        }
    }
    impl Geometry {
        pub fn label(&self, name: &str) -> Rectangle {
            self.labels
                .iter()
                .find(|(s, _)| s == name)
                .unwrap_or_else(|| panic!("missing {name}"))
                .1
        }
    }
    pub struct Scene<'a> {
        ui: UserInterface<'a, Message, Theme, Renderer>,
        size: Size<u32>,
        scale: f32,
    }
    impl<'a> Scene<'a> {
        pub fn new(
            view: Element<'a, Message>,
            r: &mut Renderer,
            w: u32,
            h: u32,
            scale: f32,
        ) -> Self {
            Self {
                ui: UserInterface::build(view, Size::new(w as f32, h as f32), Cache::new(), r),
                size: Size::new((w as f32 * scale) as u32, (h as f32 * scale) as u32),
                scale,
            }
        }
        pub fn rebuild(self, view: Element<'a, Message>, r: &mut Renderer) -> Self {
            let logical = Size::new(
                self.size.width as f32 / self.scale,
                self.size.height as f32 / self.scale,
            );
            let cache = self.ui.into_cache();
            Self {
                ui: UserInterface::build(view, logical, cache, r),
                size: self.size,
                scale: self.scale,
            }
        }
        pub fn geometry(&mut self, r: &Renderer, focus: Option<Id>) -> Geometry {
            let mut g = Geometry { focus, ..Default::default() };
            self.ui.operate(r, &mut g);
            g
        }
        pub fn send(
            &mut self,
            r: &mut Renderer,
            events: &[Event],
            cursor: mouse::Cursor,
        ) -> Vec<Message> {
            let mut msgs = vec![];
            self.ui.update(events, cursor, r, &mut clipboard::Null, &mut msgs);
            msgs.retain(|m| !matches!(m, Message::None));
            msgs
        }
        pub fn click(&mut self, r: &mut Renderer, p: Point) -> Vec<Message> {
            self.send(
                r,
                &[
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                ],
                mouse::Cursor::Available(p),
            )
        }
        pub fn draw(&mut self, r: &mut Renderer, t: &Theme, name: &str) -> Vec<u8> {
            let cursor = mouse::Cursor::Unavailable;
            let _ = self.send(
                r,
                &[Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
                cursor,
            );
            self.ui.draw(r, t, &Style { text_color: t.palette().text }, cursor);
            let pixels = r.screenshot(self.size, self.scale, t.palette().background);
            let (w, h) = (self.size.width, self.size.height);
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            assert!(
                pixels.chunks_exact(4).filter(|p| *p != &pixels[..4]).count() > 150,
                "blank {name}"
            );
            let path =
                std::path::PathBuf::from(std::env::var_os("SHIJU_COLLAB_41_CHILD_FRAMES").unwrap());
            image::save_buffer(
                path.join(format!("{name}.png")),
                &pixels,
                w,
                h,
                image::ColorType::Rgba8,
            )
            .unwrap();
            println!("{name} {w}x{h}");
            pixels
        }
    }
}
use frames::{Scene, isolated};

async fn observe(surface: Surface, id: &str) -> Box<App> {
    let mut app = Box::new(App::new().0);
    let win = setup_agent_launch(&mut app, surface);
    app.general_settings.desktop_locale = DesktopLocale::SimplifiedChinese;
    let state = surface.state_mut(&mut app);
    let source =
        if surface == Surface::Terminal { Source::Local(None) } else { Source::Gateway(None) };
    let key = collab_editor_key(state, win, source);
    let mut snap = collab_38_snapshot(id, 3);
    snap.run.summary = "审查進度 · review 🧭 ".repeat(100);
    let (client, server) = workbench_recovery_desktop_gateway(vec![
        ("200 OK", json!({"runs":[snap.run],"next_cursor":null})),
        ("200 OK", json!(snap)),
    ]);
    state.client = Some(client);
    let token = open_collab_editor(state, &key);
    let _ = update::update_window(
        state,
        win,
        Action::Collaboration(Edit::Loaded(
            token.clone(),
            Ok(serde_json::from_value(json!({"modes":[],"agents":[],"actions":[]})).unwrap()),
        )),
        true,
    );
    for action in [Edit::History(token.clone(), false), Edit::Select(token, snap.run.clone())] {
        let task = update::update_window(
            surface.state_mut(&mut app),
            win,
            Action::Collaboration(action),
            true,
        );
        apply_launch_outputs(&mut app, task.map(move |m| surface.route_message(m))).await;
    }
    assert_eq!(server.join().unwrap().len(), 2);
    assert_eq!(
        surface.state(&app).collaboration[&key].selected_view().unwrap().snapshot(),
        Some(&snap)
    );
    app
}

fn host(app: &App, surface: Surface) -> Element<'_, Message> {
    match surface {
        Surface::Workbench => view::view(app, app.main_window_id.unwrap()),
        Surface::Terminal => view::terminal_overlay(
            app,
            iced::widget::button("background")
                .width(Length::Fill)
                .height(Length::Fill)
                .on_press(Message::Chat(Box::new(crate::app::message::ChatMessage::SendPressed)))
                .into(),
        ),
    }
}

#[tokio::test]
async fn collab_41_windows_and_dock_scroll_close() {
    isolated(module_path!(), "collab_41_windows_and_dock_scroll_close", async |mut r| {
        let mut first = observe(Surface::Workbench, "window-a").await;
        let second = observe(Surface::Workbench, "window-b").await;
        let dock = observe(Surface::Terminal, "dock-c").await;
        assert_ne!(first.main_window_id, second.main_window_id);
        let Some(Dialog::Collaboration(key, token)) = &first.cli_workbench.dialog else {
            panic!("missing dialog")
        };
        let key = key.clone();
        let token = token.clone();
        type_collab(&mut first.cli_workbench, second.main_window_id.unwrap(), token, 'x');
        assert!(first.cli_workbench.collaboration[&key].draft.body().is_empty());
        let mut dismiss = None;
        let mut previous = None;
        for (app, surface, id) in [
            (&*first, Surface::Workbench, "window-a"),
            (&*second, Surface::Workbench, "window-b"),
            (&*dock, Surface::Terminal, "dock-c"),
        ] {
            let mut scene = Scene::new(host(app, surface), &mut r, 1040, 780, 1.);
            let before = scene.draw(&mut r, &Theme::Dark, id);
            if let Some(old) = previous.replace(before.clone()) {
                assert!(old != before);
            }
            let g = scene.geometry(&r, None);
            let run = g.label(id);
            assert!(
                g.labels
                    .iter()
                    .all(|(s, _)| !["window-a", "window-b", "dock-c"].contains(&s.as_str())
                        || s == id)
            );
            let (viewport, _, _) = g
                .scrolls
                .iter()
                .find(|(b, c, _)| b.contains(run.center()) && c.height > b.height)
                .unwrap();
            assert!(scene.click(&mut r, run.center()).is_empty());
            let wheel = iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
                delta: iced::mouse::ScrollDelta::Lines { x: 0., y: -5. },
            });
            assert!(
                scene
                    .send(&mut r, &[wheel], iced::mouse::Cursor::Available(run.center()))
                    .is_empty()
            );
            let after = scene.draw(&mut r, &Theme::Dark, &format!("{id}-scroll"));
            assert!(before != after);
            let scrolled = scene.geometry(&r, None);
            assert!(scrolled.scrolls.iter().any(|(b, _, v)| b == viewport && v.y > 0.));
            assert_eq!(g.label("返回"), scrolled.label("返回"));
            let mut scene = scene.rebuild(host(app, surface), &mut r);
            let restored = scene.geometry(&r, None);
            let offset =
                |g: &frames::Geometry| g.scrolls.iter().find(|(b, _, _)| b == viewport).unwrap().2;
            assert_eq!(offset(&restored), offset(&scrolled));
            let close = scene.click(&mut r, scrolled.label("返回").center());
            let [Message::CliWorkbench(event)] = close.as_slice() else {
                panic!("unexpected background action")
            };
            if id == "window-a" {
                dismiss = Some(close[0].clone());
            }
            let event = match event.as_ref() {
                Event::Terminal(inner) if surface == Surface::Terminal => inner.as_ref(),
                e if surface == Surface::Workbench => e,
                _ => panic!("cross-surface dismiss"),
            };
            assert!(
                matches!(event,Event::Window(w,Action::Dismiss) if Some(*w)==app.main_window_id)
            );
        }
        let _ = first.update(dismiss.unwrap());
        assert!(first.cli_workbench.dialog.is_none());
        assert!(second.cli_workbench.dialog.is_some() && dock.terminal_ssh.dialog.is_some());
    })
    .await;
}

#[tokio::test]
async fn collab_41_native_preview_is_separate_from_acp() {
    isolated(module_path!(), "collab_41_native_preview_is_separate_from_acp", async |mut r| {
        let mut app = App::new().0;
        let win = setup_agent_launch(&mut app, Surface::Workbench);
        app.general_settings.desktop_locale = DesktopLocale::SimplifiedChinese;
        let mut native = session("a", "managed", Process::Running);
        native.target = CliWorkbenchTarget::ManagedCodex { model: "configured".into() };
        native.capabilities.delivery = CliWorkbenchDeliveryCapability::Draft;
        native.capabilities.terminal = true;
        let mut p = project("a", vec![native, session("a", "structured", Process::Ready)]);
        p.select("structured");
        app.cli_workbench.projects.insert("a".into(), p);
        app.cli_workbench.terminal_available = true;
        let mut acp = None;
        for id in ["structured", "managed"] {
            let state = &mut app.cli_workbench;
            state.projects.get_mut("a").unwrap().select(id);
            let key = collab_editor_key(state, win, Source::Gateway(Some(id.into())));
            let token = open_collab_editor(state, &key);
            type_collab(state, win, token.clone(), '稿');
            let _ = update::update_window(
                state,
                win,
                Action::Collaboration(Edit::Preview(token)),
                true,
            );
            let editor = &state.collaboration[&key];
            assert_eq!(editor.preview.is_some(), id == "managed");
            assert!(editor.run.is_none());
            let mut scene = Scene::new(host(&app, Surface::Workbench), &mut r, 960, 760, 1.);
            let pixels = scene.draw(&mut r, &Theme::Light, id);
            let g = scene.geometry(&r, None);
            assert_eq!(g.labels.iter().any(|(s, _)| s == "待人工发送"), id == "managed");
            if id == "structured" {
                assert!(g.labels.iter().any(|(s, _)| s.contains("ACP")));
                acp = Some(pixels);
            } else {
                assert!(pixels != acp.take().unwrap());
                assert!(matches!(
                    scene.click(&mut r, g.label("返回").center()).as_slice(),
                    [Message::CliWorkbench(__inner)]
                 if matches!(__inner.as_ref(), Event::Window(
                        _,
                        Action::Collaboration(Edit::Abandon(..))
                    ))));
            }
            drop(scene);
            let _ = update::update_window(&mut app.cli_workbench, win, Action::Dismiss, true);
        }
    })
    .await;
}
