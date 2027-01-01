use std::ffi::{CString, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gateway_endpoint::GatewayEndpoint;
use iced::widget::{button, column, container, image, row, text};
use iced::{Element, Length, Subscription, Task};
use vw_gateway_client::media::{MediaAsset, MediaJobId, MediaSessionQuery};

use crate::app::{App, Message, Screen, message::chat::media_jobs, state::ToastKind};
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_muted_text_style,
};

const PLAY_ERROR: &str = "无法播放媒体文件";
const FRAME_EDGE: u32 = 640;
const START_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, PartialEq)]
pub(crate) enum Source {
    File { path: String, sequence: u64, attachment: bool },
    Asset { job: MediaJobId, asset: MediaAsset },
}

impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChatVideoSource")
    }
}

impl Source {
    pub(crate) fn file(path: String, sequence: u64) -> Option<Self> {
        Self::local_file(path, sequence, false)
    }

    pub(crate) fn attachment(path: &str, sequence: u64) -> Option<Self> {
        use desktop_chat_view::message_view::markdown_links::LinkTarget;
        let LinkTarget::File(path) = LinkTarget::parse(path)? else { return None };
        Self::local_file(path, sequence, true)
    }

    fn local_file(path: String, sequence: u64, attachment: bool) -> Option<Self> {
        let path_ref = Path::new(&path);
        (path_ref.is_absolute()
            && path_ref
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
            && crate::app::config::gateway_client_endpoint().is_loopback())
        .then_some(Self::File { path, sequence, attachment })
    }
}

#[derive(Debug, Clone)]
pub(crate) enum VideoFile {
    Local(PathBuf),
    Cached(Arc<tempfile::TempPath>),
}

impl VideoFile {
    fn path(&self) -> &Path {
        match self {
            Self::Local(path) => path,
            Self::Cached(file) => file.as_ref().as_ref(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Open(Source),
    Ready(u64, Result<VideoFile, &'static str>),
    Tick,
    Toggle(u64),
    Close(u64),
}

#[derive(Default)]
pub(crate) struct State {
    next: u64,
    active: Option<Playback>,
}

struct Playback {
    id: u64,
    session: String,
    screen: Screen,
    tab: Option<String>,
    window: Option<iced::window::Id>,
    gateway_generation: u64,
    source: Source,
    player: Option<Player>,
    frame: Option<image::Handle>,
    playing: bool,
    ended: bool,
}

impl Playback {
    fn is_current(&self, app: &App) -> bool {
        Some(&self.session) == app.session_state.active_session_id.as_ref()
            && self.screen == app.navigation_tabs.screen
            && self.tab == app.navigation_tabs.active_tab_id
            && self.window == app.main_window_id
            && self.gateway_generation == app.session_state.session_view_cache.navigation_generation
    }
}

pub(crate) fn event(action: Event) -> Message {
    Message::ChatVideo(Box::new(action))
}

pub(crate) fn close_if_stale(app: &mut App) {
    if app.chat_video.active.as_ref().is_some_and(|video| !video.is_current(app)) {
        close(app);
    }
}

pub(crate) fn close(app: &mut App) {
    if let Some(video) = app.chat_video.active.take()
        && let Some(window) = video.window
    {
        app.main_windows.request_redraw(window);
    }
}

pub(crate) fn subscription(app: &App) -> Subscription<Message> {
    if app.chat_video.active.as_ref().is_some_and(|video| video.playing && video.player.is_some()) {
        iced::time::every(Duration::from_millis(33)).map(|_| event(Event::Tick))
    } else {
        Subscription::none()
    }
}

pub(crate) fn has_open_link(app: &App) -> bool {
    app.chat_video.active.as_ref().is_some_and(|video| {
        matches!(&video.source, Source::File { attachment: false, .. }) && video.is_current(app)
    })
}

pub(crate) fn view<'a>(app: &App, source: &Source) -> Option<Element<'a, Message>> {
    let video = app
        .chat_video
        .active
        .as_ref()
        .filter(|video| &video.source == source && video.is_current(app))?;
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let control = |label, action| {
        button(text(i18n.__(label).to_owned()).size(13))
            .padding([5, 8])
            .style(rounded_action_btn_style)
            .on_press(event(action))
    };
    let mut controls = row![].spacing(6).align_y(iced::Alignment::Center);
    if video.frame.is_none() && !video.ended {
        controls = controls
            .push(text(i18n.__("加载中").to_owned()).size(13).style(settings_muted_text_style));
    } else {
        controls = controls.push(control(
            if video.playing { "暂停播放" } else { "播放" },
            Event::Toggle(video.id),
        ));
    }
    controls = controls.push(control("关闭", Event::Close(video.id)));

    let mut content = column![].spacing(6).width(Length::Fill);
    if let Some(frame) = &video.frame {
        content = content.push(
            container(
                image(frame.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(iced::ContentFit::Contain),
            )
            .width(Length::Fill)
            .height(Length::Fixed(300.0))
            .style(|_| container::Style::default().background(iced::Color::BLACK)),
        );
    }
    Some(container(content.push(controls)).width(Length::Fill).max_width(560).into())
}

async fn prepare(
    source: Source,
    endpoint: GatewayEndpoint,
    session: String,
) -> Result<VideoFile, &'static str> {
    match source {
        Source::File { path, .. } => {
            if !endpoint.is_loopback() {
                return Err(PLAY_ERROR);
            }
            let transport =
                gateway_http::GatewayTransport::new(endpoint).map_err(|_| PLAY_ERROR)?;
            let client = gateway_desktop_settings::GatewayDesktopSettingsClient::new(transport);
            match client.desktop_external_path_kind(&path).await {
                Ok(vw_api_file::file::FileNodeKind::File) => Ok(VideoFile::Local(path.into())),
                _ => Err(PLAY_ERROR),
            }
        }
        Source::Asset { job, asset } => media_jobs::cache_asset_file(
            endpoint,
            &MediaSessionQuery { session_id: session },
            job,
            &asset,
        )
        .await
        .map(VideoFile::Cached),
    }
}

pub(crate) fn update(app: &mut App, action: Event) -> Task<Message> {
    close_if_stale(app);
    match action {
        Event::Open(source) => {
            app.request_window_redraw();
            let Some(session) = app.session_state.active_session_id.clone() else {
                return Task::none();
            };
            if let Some(video) = app.chat_video.active.as_ref()
                && video.source == source
            {
                return Task::none();
            }
            let id = app.chat_video.next.wrapping_add(1);
            app.chat_video.next = id;
            app.chat_video.active = Some(Playback {
                id,
                session: session.clone(),
                screen: app.navigation_tabs.screen,
                tab: app.navigation_tabs.active_tab_id.clone(),
                window: app.main_window_id,
                gateway_generation: app.session_state.session_view_cache.navigation_generation,
                source: source.clone(),
                player: None,
                frame: None,
                playing: true,
                ended: false,
            });
            let endpoint = crate::app::config::gateway_client_endpoint();
            Task::perform(prepare(source, endpoint, session), move |result| {
                event(Event::Ready(id, result))
            })
        }
        Event::Ready(id, result) => {
            let Some(video) = app.chat_video.active.as_mut().filter(|video| video.id == id) else {
                return Task::none();
            };
            match result.and_then(Player::open) {
                Ok(player) => video.player = Some(player),
                Err(error) => return playback_error(app, error),
            }
            Task::none()
        }
        Event::Tick => {
            let Some(video) = app.chat_video.active.as_mut().filter(|video| video.playing) else {
                return Task::none();
            };
            let Some(player) = &mut video.player else { return Task::none() };
            match player.frame() {
                Frame::Ready(frame) => {
                    video.frame = Some(frame);
                    app.request_window_redraw();
                }
                Frame::Ended if video.frame.is_some() => {
                    video.playing = false;
                    video.ended = true;
                    app.request_window_redraw();
                }
                Frame::Ended | Frame::Failed => return playback_error(app, PLAY_ERROR),
                Frame::Waiting
                    if video.frame.is_none() && player.started.elapsed() >= START_TIMEOUT =>
                {
                    return playback_error(app, PLAY_ERROR);
                }
                Frame::Waiting => {}
            }
            Task::none()
        }
        Event::Toggle(id) => {
            if let Some(video) = app.chat_video.active.as_mut().filter(|video| video.id == id)
                && let Some(player) = &video.player
            {
                if video.playing {
                    player.pause();
                } else {
                    player.play(video.ended);
                    video.ended = false;
                }
                video.playing = !video.playing;
            }
            Task::none()
        }
        Event::Close(id) => {
            if app.chat_video.active.as_ref().is_some_and(|video| video.id == id) {
                close(app);
            }
            Task::none()
        }
    }
}

fn playback_error(app: &mut App, error: &'static str) -> Task<Message> {
    close(app);
    app.show_localized_toast(ToastKind::Error, error, vec![])
}

unsafe extern "C" {
    fn shiju_chat_video_open(path: *const std::ffi::c_char) -> *mut c_void;
    fn shiju_chat_video_close(handle: *mut c_void);
    fn shiju_chat_video_play(handle: *mut c_void, restart: bool);
    fn shiju_chat_video_pause(handle: *mut c_void);
    fn shiju_chat_video_frame(
        handle: *mut c_void,
        rgba: *mut u8,
        edge: u32,
        width: *mut u32,
        height: *mut u32,
    ) -> std::ffi::c_int;
}

struct Player {
    handle: NonNull<c_void>,
    started: Instant,
    _file: VideoFile,
    pixels: Vec<u8>,
}

enum Frame {
    Waiting,
    Ready(image::Handle),
    Ended,
    Failed,
}

impl Player {
    fn open(file: VideoFile) -> Result<Self, &'static str> {
        let path = CString::new(file.path().as_os_str().as_bytes()).map_err(|_| PLAY_ERROR)?;
        // The native player copies the path and returns an owned handle.
        let handle =
            NonNull::new(unsafe { shiju_chat_video_open(path.as_ptr()) }).ok_or(PLAY_ERROR)?;
        Ok(Self {
            handle,
            started: Instant::now(),
            _file: file,
            pixels: vec![0; FRAME_EDGE as usize * FRAME_EDGE as usize * 4],
        })
    }

    fn frame(&mut self) -> Frame {
        let (mut width, mut height) = (0, 0);
        // The buffer holds edge × edge RGBA pixels and is borrowed only for this call.
        match unsafe {
            shiju_chat_video_frame(
                self.handle.as_ptr(),
                self.pixels.as_mut_ptr(),
                FRAME_EDGE,
                &mut width,
                &mut height,
            )
        } {
            1 => Frame::Ready(image::Handle::from_rgba(
                width,
                height,
                self.pixels[..width as usize * height as usize * 4].to_vec(),
            )),
            2 => Frame::Ended,
            0 => Frame::Waiting,
            _ => Frame::Failed,
        }
    }

    fn pause(&self) {
        // The handle remains valid until this Player is dropped.
        unsafe { shiju_chat_video_pause(self.handle.as_ptr()) };
    }

    fn play(&self, restart: bool) {
        // The handle remains valid until this Player is dropped.
        unsafe { shiju_chat_video_play(self.handle.as_ptr(), restart) };
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Release the owned player before the cached file is removed.
        unsafe { shiju_chat_video_close(self.handle.as_ptr()) };
    }
}
