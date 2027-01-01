use iced::advanced::graphics::futures::MaybeSend;
use iced::{Task, window};

#[cfg(not(target_arch = "wasm32"))]
#[path = "window_recovery.rs"]
pub(super) mod recovery;

const MAIN_WINDOW_SIZE: iced::Size = iced::Size { width: 1720.0, height: 1000.0 };
const CASCADE_WINDOW_OFFSET: f32 = 28.0;
const CASCADE_MIN_COORD: f32 = -4096.0;
const CASCADE_MAX_COORD: f32 = 4096.0;

fn main_window_platform_settings() -> window::settings::PlatformSpecific {
    #[cfg(target_os = "macos")]
    {
        window::settings::PlatformSpecific {
            title_hidden: true,
            titlebar_transparent: true,
            fullsize_content_view: true,
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        window::settings::PlatformSpecific::default()
    }
}

pub fn main_window_settings(is_primary: bool) -> window::Settings {
    main_window_settings_with_position(is_primary, window::Position::Centered)
}

fn main_window_settings_with_position(
    is_primary: bool,
    position: window::Position,
) -> window::Settings {
    let window = window::Settings {
        size: MAIN_WINDOW_SIZE,
        #[cfg(not(target_arch = "wasm32"))]
        min_size: Some(iced::Size::new(420.0, 480.0)),
        maximized: is_primary
            && cfg!(all(not(target_arch = "wasm32"), not(target_os = "macos"), not(windows))),
        position,
        transparent: cfg!(any(target_os = "macos", windows)),
        platform_specific: main_window_platform_settings(),
        exit_on_close_request: false,
        visible: !cfg!(windows),
        ..Default::default()
    };

    #[cfg(target_arch = "wasm32")]
    let window = {
        let mut window = window;
        window.platform_specific.target = Some("vibe-window-app-container".to_string());
        window
    };

    window
}

impl crate::app::App {
    pub(crate) fn next_main_window_position(
        is_primary: bool,
        current_position: (f32, f32),
    ) -> window::Position {
        if is_primary || current_position == (0.0, 0.0) {
            return window::Position::Centered;
        }
        let (x, y) = current_position;
        if !x.is_finite() || !y.is_finite() {
            return window::Position::Centered;
        }
        window::Position::Specific(iced::Point::new(
            (x + CASCADE_WINDOW_OFFSET).clamp(CASCADE_MIN_COORD, CASCADE_MAX_COORD),
            (y + CASCADE_WINDOW_OFFSET).clamp(CASCADE_MIN_COORD, CASCADE_MAX_COORD),
        ))
    }

    #[cfg(windows)]
    pub fn prepare_windows_main_window(id: window::Id) -> Task<crate::app::Message> {
        Self::prepare_windows_window(id, true)
    }

    #[cfg(windows)]
    fn prepare_windows_window(id: window::Id, maximized: bool) -> Task<crate::app::Message> {
        window::run(id, |handle| {
            if let Err(error) = desktop_platform::windows_title_bar::install(handle) {
                tracing::warn!(%error, "Windows 主窗口使用默认标题栏");
            }
        })
        .discard()
        .chain(window::set_mode(id, window::Mode::Windowed))
        .chain(window::maximize(id, maximized))
        .chain(windows_title_bar_insets(id))
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn release_main_window(&mut self) -> Task<crate::app::Message> {
        let Some(id) = self.main_windows.active_id().or(self.main_window_id) else {
            return Task::none();
        };
        let _ = self.remove_main_window(id);
        if self.main_window_id == Some(id) {
            self.main_window_id = None;
        }
        crate::app::deep_links::take_reopen_request();
        self.released_main_windows.push(id);
        window::close(id)
    }

    pub(crate) fn open_new_main_window(
        &mut self,
        project: Option<String>,
        session: Option<String>,
    ) -> Task<crate::app::Message> {
        if self.shutdown_requested {
            return Task::none();
        }
        let is_primary = self.main_windows.is_empty();
        let position = Self::next_main_window_position(is_primary, self.window_position);
        let (new_id, open) = window::open(main_window_settings_with_position(is_primary, position));
        let mut state = crate::app::state::window_state::MainWindowState::for_new_window(self);
        if !is_primary {
            state.main_tabs = crate::app::main_tabs::State::for_secondary();
        }
        if let window::Position::Specific(point) = position {
            state.window_position = (point.x, point.y);
        }
        let project = project.filter(|value| !value.trim().is_empty());
        let session = session.filter(|value| !value.trim().is_empty());
        self.insert_secondary_window(new_id, state);
        self.swap_in_window(new_id);

        #[cfg(windows)]
        let prepare = Self::prepare_windows_main_window(new_id);
        #[cfg(target_os = "macos")]
        let prepare = self.restore_main_window_state_for(new_id, is_primary);
        #[cfg(not(any(windows, target_os = "macos")))]
        let prepare = Task::none();

        let target_task = match (project, session) {
            (Some(proj), Some(sid)) => {
                let cached_info = self
                    .session_state
                    .sessions
                    .iter()
                    .chain(self.workspace_state.project_sessions.values().flatten())
                    .find(|info| info.id == sid && info.is_user_navigable())
                    .cloned();
                if let Some(info) = cached_info {
                    crate::app::message::project::open_project_session(
                        self,
                        proj,
                        sid,
                        Some(info),
                        None,
                    )
                } else {
                    let open_proj = self.open_project_and_index(proj.clone());
                    let open_session = crate::app::message::project::update(
                        self,
                        crate::app::message::ProjectMessage::OpenProjectSessionPressed(proj, sid),
                    );
                    Task::batch([open_proj, open_session])
                }
            }
            (Some(proj), None) => crate::app::message::project::update(
                self,
                crate::app::message::ProjectMessage::OpenRecentPressed(proj),
            ),
            (None, None) | (None, Some(_)) => self.open_first_recent_project_or_home(),
        }
        .map(move |msg| crate::app::impls::wrap_for_window(new_id, msg));

        let backdrop = self.apply_native_backdrop_to_window(new_id);
        Task::batch([
            open.discard().chain(prepare).chain(backdrop).chain(show_main_window(new_id)),
            target_task,
        ])
    }

    pub(crate) fn reopen_main_window(&mut self) -> Task<crate::app::Message> {
        if let Some(id) = self.main_windows.active_id().or(self.main_window_id) {
            return show_main_window(id);
        }
        #[cfg(target_os = "macos")]
        {
            if self.shutdown_requested {
                return Task::none();
            }
            let (id, open) = window::open(main_window_settings(true));
            self.register_primary_window(id);
            let restore = self.restore_main_window_state_for(id, true);
            let backdrop = self.apply_native_backdrop_to_window(id);
            return open.discard().chain(restore).chain(backdrop).chain(show_main_window(id));
        }
        #[cfg(not(target_os = "macos"))]
        Task::none()
    }

    pub fn map_window_backdrop_preference(
        pref: desktop_theme::WindowBackdropPreference,
    ) -> desktop_platform::window_backdrop::NativeWindowBackdrop {
        use desktop_platform::window_backdrop::NativeWindowBackdrop;
        use desktop_theme::WindowBackdropPreference;

        match pref {
            WindowBackdropPreference::None => NativeWindowBackdrop::None,
            WindowBackdropPreference::Vibrancy => NativeWindowBackdrop::UnderWindowVibrancy,
            WindowBackdropPreference::Mica => NativeWindowBackdrop::Mica,
            WindowBackdropPreference::Acrylic => NativeWindowBackdrop::Acrylic,
            WindowBackdropPreference::LiquidGlass => NativeWindowBackdrop::LiquidGlass,
        }
    }

    pub fn effective_native_backdrop(
        &self,
    ) -> desktop_platform::window_backdrop::NativeWindowBackdrop {
        let supported = desktop_platform::window_backdrop::supports_native_backdrop();
        Self::map_window_backdrop_preference(self.appearance.requested_window_backdrop(supported))
    }

    pub(crate) fn main_window_ids(&self) -> Vec<window::Id> {
        let mut ids: Vec<window::Id> = self.main_windows.ordered_ids().to_vec();
        if ids.is_empty()
            && let Some(id) = self.main_window_id
        {
            ids.push(id);
        }
        if let Some(pet_id) = self.task_pet_window_id {
            ids.retain(|id| *id != pet_id);
        }
        ids
    }

    pub fn apply_native_backdrop_to_window(&self, id: window::Id) -> Task<crate::app::Message> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !desktop_platform::window_backdrop::supports_native_backdrop() {
                return Task::none();
            }
            let backdrop = self.effective_native_backdrop();
            let dark = self.appearance.app_theme.extended_palette().is_dark;
            window::run(id, move |handle| {
                match desktop_platform::window_backdrop::apply_window_backdrop(
                    handle, backdrop, dark,
                ) {
                    Ok(desktop_platform::window_backdrop::BackdropApplyOutcome::Unsupported(
                        reason,
                    )) => {
                        tracing::debug!(
                            target: "vw_desktop",
                            ?backdrop,
                            reason,
                            "native window backdrop unsupported"
                        );
                    }
                    Ok(_) => {}
                    Err(error) => {
                        tracing::warn!(
                            target: "vw_desktop",
                            ?backdrop,
                            %error,
                            "failed to apply native window backdrop"
                        );
                    }
                }
            })
            .discard()
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = id;
            Task::none()
        }
    }

    pub fn apply_native_backdrop_to_windows(&self) -> Task<crate::app::Message> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !desktop_platform::window_backdrop::supports_native_backdrop() {
                return Task::none();
            }
            let ids = self.main_window_ids();
            if ids.is_empty() {
                return Task::none();
            }
            Task::batch(ids.into_iter().map(|id| self.apply_native_backdrop_to_window(id)))
        }
        #[cfg(target_arch = "wasm32")]
        {
            Task::none()
        }
    }

    pub fn refresh_appearance_runtime_only(&mut self) -> Task<crate::app::Message> {
        let supported = desktop_platform::window_backdrop::supports_native_backdrop();
        let task = match self.appearance.refresh_appearance_runtime(supported) {
            Some(key) => spawn_frosted_wallpaper_task(key),
            None => Task::none(),
        };
        if !self.should_animate_ambient_glow() {
            self.ambient_glow_phase = 0.0;
        }
        task
    }

    pub fn finish_appearance_runtime_sync(
        &mut self,
        pending_frosted: Option<desktop_theme::FrostedCacheKey>,
    ) -> Task<crate::app::Message> {
        if !self.should_animate_ambient_glow() {
            self.ambient_glow_phase = 0.0;
        }
        let frosted = pending_frosted.map(spawn_frosted_wallpaper_task).unwrap_or_else(Task::none);
        let backdrop = self.apply_native_backdrop_to_windows();
        match (frosted.units(), backdrop.units()) {
            (0, 0) => Task::none(),
            (_, 0) => frosted,
            (0, _) => backdrop,
            _ => Task::batch([frosted, backdrop]),
        }
    }

    pub fn sync_appearance_runtime(&mut self) -> Task<crate::app::Message> {
        let supported = desktop_platform::window_backdrop::supports_native_backdrop();
        let pending_frosted = self.appearance.refresh_appearance_runtime(supported);
        self.finish_appearance_runtime_sync(pending_frosted)
    }

    pub fn restore_main_window_state(&mut self) -> Task<crate::app::Message> {
        let Some(id) = self.main_windows.active_id().or(self.main_window_id) else {
            return Task::none();
        };
        let is_primary = self.main_windows.ordered_ids().first().copied() == Some(id)
            || self.main_windows.is_empty();
        self.restore_main_window_state_for(id, is_primary)
    }

    pub(crate) fn restore_main_window_state_for(
        &mut self,
        id: window::Id,
        autosave: bool,
    ) -> Task<crate::app::Message> {
        #[cfg(target_os = "macos")]
        {
            self.startup_resize_checked = true;
            window::run(id, move |handle| {
                if let Err(error) =
                    desktop_platform::window::restore_native_frame_with_autosave(handle, autosave)
                {
                    tracing::warn!(%error, "恢复主窗口位置失败");
                }
            })
            .discard()
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (id, autosave);
            Task::none()
        }
    }
}

#[cfg(windows)]
pub(crate) fn windows_title_bar_insets(id: window::Id) -> Task<crate::app::Message> {
    window::run(id, desktop_platform::windows_title_bar::insets).then(move |insets| {
        insets.map_or_else(Task::none, |insets| {
            Task::done(crate::app::Message::View(Box::new(
                crate::app::message::ViewMessage::WindowsTitleBar(id, insets),
            )))
        })
    })
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn hide_main_window<T: MaybeSend + 'static>(id: window::Id) -> Task<T> {
    window::set_mode(id, window::Mode::Hidden)
}

pub(crate) fn show_main_window<T: MaybeSend + 'static>(id: window::Id) -> Task<T> {
    #[cfg(target_os = "macos")]
    return desktop_platform::window::show_main_window(id);
    #[cfg(not(target_os = "macos"))]
    {
        Task::none()
            .chain(window::minimize(id, false))
            .chain(window::set_mode(id, window::Mode::Windowed))
            .chain(window::gain_focus(id))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn spawn_frosted_wallpaper_task(
    key: desktop_theme::FrostedCacheKey,
) -> Task<crate::app::Message> {
    let Some(themes_root) = desktop_theme::current_themes_root() else {
        return Task::none();
    };
    let cache_root = desktop_theme::frosted_cache_dir(themes_root);
    Task::perform(
        async move {
            let task_key = key.clone();
            let result = tokio::task::spawn_blocking(move || {
                let prepared = desktop_theme::prepare_frosted_wallpaper(&cache_root, &task_key)?;
                let _ = desktop_theme::prune_frosted_cache_dir(
                    &cache_root,
                    desktop_theme::FROSTED_CACHE_MAX_MEMORY_ENTRIES.saturating_mul(2),
                );
                Ok::<_, anyhow::Error>(prepared.handle)
            })
            .await;
            match result {
                Ok(Ok(handle)) => Some((key, handle)),
                Ok(Err(error)) => {
                    tracing::warn!(
                        target: "vw_desktop",
                        source = %key.source_path.display(),
                        blur_radius = key.blur_radius,
                        is_dark = key.is_dark,
                        %error,
                        "failed to prepare frosted wallpaper"
                    );
                    None
                }
                Err(error) => {
                    tracing::warn!(
                        target: "vw_desktop",
                        %error,
                        "frosted wallpaper worker task panicked or was cancelled"
                    );
                    None
                }
            }
        },
        |ready| match ready {
            Some((key, handle)) => crate::app::Message::FrostedWallpaperReady {
                key: Box::new(key),
                handle: Box::new(handle),
            },
            None => crate::app::Message::None,
        },
    )
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn spawn_frosted_wallpaper_task(
    _key: desktop_theme::FrostedCacheKey,
) -> Task<crate::app::Message> {
    Task::none()
}
