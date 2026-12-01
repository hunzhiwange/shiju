//! 原生资源只在 UI 线程创建、保存和销毁；启动项操作由后台任务调用。

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use vw_api_app_identity::AppId;

pub enum TrayEvent {
    Show,
    Quit,
    NewChat,
    Search,
    OpenChat {
        directory: String,
        id: String,
    },
    CheckUpdate,
    OpenApp(AppId),
    ProviderSwitch(String),
}

const APP_PAGES: &[(AppId, &str, &str)] = &[
    (AppId::Claude, "shiju.tray.app.claude", "Claude"),
    (AppId::ClaudeDesktop, "shiju.tray.app.claude-desktop", "Claude Desktop"),
    (AppId::Codex, "shiju.tray.app.codex", "Codex"),
    (AppId::Gemini, "shiju.tray.app.gemini", "Gemini"),
    (AppId::GrokBuild, "shiju.tray.app.grokbuild", "Grok Build"),
    (AppId::OpenCode, "shiju.tray.app.opencode", "OpenCode"),
    (AppId::OpenClaw, "shiju.tray.app.openclaw", "OpenClaw"),
    (AppId::Hermes, "shiju.tray.app.hermes", "Hermes"),
    (AppId::Pi, "shiju.tray.app.pi", "Pi"),
    (AppId::Mcode, "shiju.tray.app.mcode", "Mcode"),
    (AppId::Kimi, "shiju.tray.app.kimi", "Kimi"),
    (AppId::Dsh, "shiju.tray.app.dsh", "Dsh"),
    (AppId::Agy, "shiju.tray.app.agy", "Agy"),
    (AppId::Omp, "shiju.tray.app.omp", "Omp"),
];

const SHOW_ID: &str = "shiju.tray.show";
const QUIT_ID: &str = "shiju.tray.quit";
const NEW_CHAT_ID: &str = "shiju.tray.chat.new";
const SEARCH_ID: &str = "shiju.tray.search";
const CHECK_UPDATE_ID: &str = "shiju.tray.check-update";
thread_local! {
    static TRAY: RefCell<Option<LocalizedTray>> = const { RefCell::new(None) };
}

struct LocalizedTray {
    _icon: TrayIcon,
    apps: Submenu,
    providers: Submenu,
    provider_rows: Vec<(String, String, MenuItem)>,
    provider_signature: String,
    show: MenuItem,
    new_chat: MenuItem,
    search: MenuItem,
    pinned: ChatMenu,
    recent: ChatMenu,
    last_chat_refresh: Option<Instant>,
    check_update: MenuItem,
    quit: MenuItem,
    status: MenuItem,
    shutting_down: bool,
    background: bool,
}

#[derive(PartialEq, Eq)]
pub struct TrayChat {
    pub directory: String,
    pub id: String,
    pub label: String,
}

struct ChatMenu {
    menu: Submenu,
    rows: Vec<(TrayChat, MenuItem)>,
}

impl ChatMenu {
    fn new(label: &str) -> Self {
        Self {
            menu: Submenu::new(label, false),
            rows: Vec::new(),
        }
    }

    fn refresh(&mut self, chats: Vec<TrayChat>) {
        if self.rows.iter().map(|(chat, _)| chat).eq(&chats) {
            return;
        }
        for (_, item) in self.rows.drain(..) {
            let _ = self.menu.remove(&item);
        }
        for chat in chats {
            let label = chat.label.replace('&', "&&");
            let item = MenuItem::new(label, true, None);
            if self.menu.append(&item).is_ok() {
                self.rows.push((chat, item));
            }
        }
    }
}

/// Update existing native items without creating a tray when the preference is disabled.
pub fn refresh_tray_locale(locale: config_ui::DesktopLocale) {
    TRAY.with(|slot| {
        if let Some(tray) = slot.borrow().as_ref() {
            let i18n = desktop_i18n::I18n::new(locale);
            tray.show.set_text(i18n.__("显示主窗口"));
            tray.new_chat.set_text(i18n.__("新建聊天"));
            tray.search.set_text(i18n.__("搜索"));
            tray.pinned.menu.set_text(i18n.__("置顶会话"));
            tray.recent.menu.set_text(i18n.__("最近会话"));
            tray.check_update.set_text(i18n.__("检查更新"));
            tray.apps.set_text(i18n.__("应用列表"));
            tray.providers.set_text(i18n.__("切换当前应用供应商"));
            tray.quit.set_text(i18n.__("退出识矩"));
            tray.status.set_text(tray_status_label(locale, tray.shutting_down, tray.background));
        }
    });
}

/// Uses only the application snapshot; no disk or SDK request runs on the UI thread.
pub fn refresh_tray_state(
    locale: config_ui::DesktopLocale,
    shutting_down: bool,
    background: bool,
) {
    TRAY.with(|slot| {
        if let Some(tray) = slot.borrow_mut().as_mut() {
            tray.shutting_down = shutting_down;
            tray.background = background;
            tray.status.set_text(tray_status_label(locale, shutting_down, background));
            tray.apps.set_enabled(!shutting_down);
            tray.show.set_enabled(!shutting_down);
            tray.new_chat.set_enabled(!shutting_down);
            tray.search.set_enabled(!shutting_down);
            tray.pinned.menu.set_enabled(!shutting_down && !tray.pinned.rows.is_empty());
            tray.recent.menu.set_enabled(!shutting_down && !tray.recent.rows.is_empty());
            tray.check_update.set_enabled(!shutting_down);
            tray.quit.set_enabled(!shutting_down);
        }
    });
}

pub fn refresh_tray_chats(snapshot: impl FnOnce() -> (Vec<TrayChat>, Vec<TrayChat>)) {
    TRAY.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(tray) = slot.as_mut() else {
            return;
        };
        // Menu polling is more frequent than the session snapshot needs to be rebuilt.
        if tray.shutting_down
            || tray
                .last_chat_refresh
                .is_some_and(|last| last.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        let (pinned, recent) = snapshot();
        tray.pinned.refresh(pinned);
        tray.recent.refresh(recent);
        tray.last_chat_refresh = Some(Instant::now());
    });
}

/// Reflect only the SDK-backed snapshot; plain items do not toggle optimistically.
pub fn refresh_tray_providers(signature: String, enabled: bool, generation: u64, rows: Option<Vec<(String, String)>>) {
    TRAY.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(tray) = slot.as_mut() else { return };
        if signature == tray.provider_signature { return }
        for (_, _, item) in tray.provider_rows.drain(..) {
            let _ = tray.providers.remove(&item);
        }
        tray.providers.set_enabled(enabled && rows.is_some());
        if let Some(rows) = rows {
            for (index, (id, label)) in rows.into_iter().enumerate() {
                let event_id = format!("shiju.tray.provider.{}.{}", generation, index);
                let item = MenuItem::with_id(event_id.clone(), label, enabled, None);
                if tray.providers.append(&item).is_ok() {
                    tray.provider_rows.push((event_id, id, item));
                }
            }
        }
        tray.provider_signature = signature;
    });
}

fn tray_status_label(
    locale: config_ui::DesktopLocale,
    shutting_down: bool,
    background: bool,
) -> &'static str {
    let i18n = desktop_i18n::I18n::new(locale);
    if shutting_down {
        i18n.__("正在退出")
    } else if background {
        i18n.__("后台运行中")
    } else {
        i18n.__("运行中")
    }
}

fn legacy_launcher() -> Result<AutoLaunch, String> {
    let executable = std::env::current_exe().map_err(|err| err.to_string())?;
    let path = executable.to_str().ok_or("启动程序路径不是有效 UTF-8")?;
    let mut builder = AutoLaunchBuilder::new();
    builder.set_app_name(if cfg!(debug_assertions) { "ShiJu-dev" } else { "ShiJu" });
    builder.set_app_path(path);
    // 只注册当前用户，不尝试机器级注册或提升权限。
    #[cfg(windows)]
    builder.set_windows_enable_mode(auto_launch::WindowsEnableMode::CurrentUser);
    builder.build().map_err(|err| err.to_string())
}

// macOS 主应用登录项必须由当前 .app 自身注册，不能指向另一个已安装版本。
#[cfg(target_os = "macos")]
fn macos_app_bundle(executable: &std::path::Path) -> Option<&std::path::Path> {
    let macos = executable.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app"
        && contents.join("Info.plist").is_file())
    .then_some(bundle)
}

fn launcher() -> Result<AutoLaunch, String> {
    #[cfg(target_os = "macos")]
    {
        let executable = std::env::current_exe().map_err(|err| err.to_string())?;
        if macos_app_bundle(&executable).is_none() {
            return Err("macOS 开机启动需从打包后的 .app 运行；请打开识矩应用后再启用".into());
        }
        AutoLaunchBuilder::new()
            .set_macos_launch_mode(auto_launch::MacOSLaunchMode::SMAppService)
            .build()
            .map_err(|err| err.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    legacy_launcher()
}

pub fn launch_at_login_enabled() -> bool {
    read_launch_at_login().unwrap_or_else(|error| {
        tracing::warn!(%error, "failed to read login launch state");
        false
    })
}

pub fn read_launch_at_login() -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    if macos_app_bundle(&std::env::current_exe().map_err(|err| err.to_string())?).is_none() {
        // 保留旧项的可关闭入口，避免升级后遗留开发目录的启动代理。
        return legacy_launcher()?.is_enabled().map_err(|err| err.to_string());
    }
    launcher()?.is_enabled().map_err(|err| err.to_string())
}

pub fn set_launch_at_login(enabled: bool) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    if !enabled {
        remove_legacy_login_item()?;
        if std::env::current_exe().ok().is_some_and(|path| macos_app_bundle(&path).is_none()) {
            return Ok(false);
        }
    }
    let launcher = launcher()?;
    // 已处于目标状态时不重复注册，避免系统拒绝重复操作。
    if launcher.is_enabled().map_err(|err| err.to_string())? != enabled {
        if enabled { launcher.enable() } else { launcher.disable() }
            .map_err(|err| err.to_string())?;
    }
    let actual = launcher.is_enabled().map_err(|err| err.to_string())?;
    if actual != enabled {
        return Err("登录项状态与请求不一致，请在系统设置 → 通用 → 登录项中检查识矩及其授权".into());
    }
    #[cfg(target_os = "macos")]
    if enabled {
        remove_legacy_login_item()?;
    }
    Ok(actual)
}

#[cfg(target_os = "macos")]
fn remove_legacy_login_item() -> Result<(), String> {
    let legacy = legacy_launcher()?;
    if legacy.is_enabled().map_err(|err| err.to_string())? {
        legacy.disable().map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Preferences {
    close_to_tray: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { close_to_tray: true }
    }
}

pub fn close_to_tray_enabled(path: Result<PathBuf, String>) -> bool {
    let result = (|| read_close_to_tray(&path?))();
    result.unwrap_or_else(|error: String| {
        tracing::warn!(%error, "failed to read close-to-tray preference");
        false
    })
}

fn read_close_to_tray(path: &std::path::Path) -> Result<bool, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Preferences::default().close_to_tray);
        }
        Err(error) => return Err(error.to_string()),
    };
    serde_json::from_slice::<Preferences>(&bytes)
        .map(|prefs| prefs.close_to_tray)
        .map_err(|err| err.to_string())
}

pub fn save_close_to_tray(path: Result<PathBuf, String>, enabled: bool) -> Result<(), String> {
    write_close_to_tray(&path?, enabled)
}

fn write_close_to_tray(path: &std::path::Path, enabled: bool) -> Result<(), String> {
    let parent = path.parent().ok_or("本机配置目录无效")?;
    std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|err| err.to_string())?;
    serde_json::to_writer(file.as_file_mut(), &Preferences { close_to_tray: enabled })
        .map_err(|err| err.to_string())?;
    file.as_file().sync_all().map_err(|err| err.to_string())?;
    file.persist(path).map_err(|err| err.to_string())?;
    Ok(())
}

pub fn ensure_tray(locale: config_ui::DesktopLocale) -> Result<(), String> {
    TRAY.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_some() {
            return Ok(());
        }
        // 测试工作线程没有原生事件循环，禁止在其上调用 AppKit。
        #[cfg(all(test, target_os = "macos"))]
        if unsafe { libc::pthread_main_np() } == 0 {
            return Err("托盘需要原生 UI 主线程".into());
        }
        let i18n = desktop_i18n::I18n::new(locale);
        let menu = Menu::new();
        let status = MenuItem::new(tray_status_label(locale, false, false), false, None);
        let apps = Submenu::new(i18n.__("应用列表"), true);
        for (_, event_id, label) in APP_PAGES {
            apps.append(&MenuItem::with_id(*event_id, *label, true, None))
                .map_err(|err| err.to_string())?;
        }
        let providers = Submenu::new(i18n.__("切换当前应用供应商"), false);
        let show = MenuItem::with_id(SHOW_ID, i18n.__("显示主窗口"), true, None);
        let new_chat = MenuItem::with_id(NEW_CHAT_ID, i18n.__("新建聊天"), true, None);
        let search = MenuItem::with_id(SEARCH_ID, i18n.__("搜索"), true, None);
        let pinned = ChatMenu::new(i18n.__("置顶会话"));
        let recent = ChatMenu::new(i18n.__("最近会话"));
        let check_update = MenuItem::with_id(CHECK_UPDATE_ID, i18n.__("检查更新"), true, None);
        let quit = MenuItem::with_id(QUIT_ID, i18n.__("退出识矩"), true, None);
        menu.append_items(&[
            &show,
            &PredefinedMenuItem::separator(),
            &new_chat,
            &search,
            &pinned.menu,
            &recent.menu,
            &PredefinedMenuItem::separator(),
            &apps,
            &providers,
            &PredefinedMenuItem::separator(),
            &status,
            &check_update,
            &quit,
        ])
        .map_err(|err| err.to_string())?;
        let image = image::load_from_memory(include_bytes!(
            "../../../../assets/logo/icons.iconset/icon_32x32.png"
        ))
        .map_err(|err| err.to_string())?
        .into_rgba8();
        let (width, height) = image.dimensions();
        let icon =
            Icon::from_rgba(image.into_raw(), width, height).map_err(|err| err.to_string())?;
        *slot = Some(LocalizedTray {
            _icon: TrayIconBuilder::new()
                .with_tooltip("ShiJu")
                .with_menu(Box::new(menu))
                // Keep the panel as a native menu: AppKit anchors it to the status
                // item on its screen and owns edge fitting and dismissal (Esc/outside click).
                .with_menu_on_left_click(true)
                .with_icon(icon)
                .build()
                .map_err(|err| err.to_string())?,
            apps,
            providers,
            provider_rows: Vec::new(),
            provider_signature: String::new(),
            show,
            new_chat,
            search,
            pinned,
            recent,
            last_chat_refresh: None,
            check_update,
            quit,
            status,
            shutting_down: false,
            background: false,
        });
        Ok(())
    })
}

pub fn remove_tray() {
    TRAY.with(|slot| {
        slot.borrow_mut().take();
    });
}

pub fn poll_tray() -> Vec<TrayEvent> {
    MenuEvent::receiver()
        .try_iter()
        // Bound work per tick even if native menu events keep arriving.
        .take(32)
        .filter_map(|event| match event.id.as_ref() {
            SHOW_ID => Some(TrayEvent::Show),
            QUIT_ID => Some(TrayEvent::Quit),
            NEW_CHAT_ID => Some(TrayEvent::NewChat),
            SEARCH_ID => Some(TrayEvent::Search),
            CHECK_UPDATE_ID => Some(TrayEvent::CheckUpdate),
            id if APP_PAGES.iter().any(|(_, event_id, _)| *event_id == id) => {
                APP_PAGES.iter().find(|(_, event_id, _)| *event_id == id)
                    .map(|(app, _, _)| TrayEvent::OpenApp(*app))
            }
            id => TRAY.with(|slot| {
                let slot = slot.borrow();
                let tray = slot.as_ref()?;
                if let Some((chat, _)) = tray
                    .pinned
                    .rows
                    .iter()
                    .chain(&tray.recent.rows)
                    .find(|(_, item)| item.id() == &event.id)
                {
                    return Some(TrayEvent::OpenChat {
                        directory: chat.directory.clone(),
                        id: chat.id.clone(),
                    });
                }
                tray.provider_rows.iter()
                    .find(|(event_id, _, _)| event_id == id)
                    .map(|(_, provider, _)| TrayEvent::ProviderSwitch(provider.clone()))
            }),
        })
        .collect()
}

#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;
