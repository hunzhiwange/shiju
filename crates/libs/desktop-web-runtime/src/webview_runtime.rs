use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const WEBVIEW_HELPER_NAME: &str = if cfg!(windows) { "vw-webview.exe" } else { "vw-webview" };
const NAVIGATION_EVENT_PREFIX: &str = "navigation ";
const TITLE_EVENT_PREFIX: &str = "title ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebviewBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct WorkBrowserLayout {
    pub window_x: f32,
    pub window_y: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub work_sidebar_width: f32,
    pub work_divider_width: f32,
    pub top_bar_height: f32,
    pub resource_header_height: f32,
    pub horizontal_inset: f32,
    pub bottom_inset: f32,
    pub split_ratio: f32,
    pub resource_fullscreen: bool,
    pub resource_half_fullscreen: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct WorkBrowserSurface {
    pub project_screen: bool,
    pub browser_resource: bool,
    pub resources_visible: bool,
    pub system_settings_open: bool,
    pub chat_fullscreen: bool,
    pub chat_half_fullscreen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkBrowserLaunch {
    pub target: String,
    pub bounds: WebviewBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkBrowserEvent {
    NavigationChanged(String),
    DocumentTitleChanged(String),
    DownloadFinished(bool),
    Focused(bool),
    #[cfg(target_os = "macos")]
    FocusRequested,
}

#[derive(Default)]
pub(crate) struct WorkBrowserPageUpdate {
    pub address: Option<String>,
    pub title: Option<String>,
    pub download_finished: Option<bool>,
}

#[derive(Debug, Default)]
pub struct EmbeddedWebviewFocus {
    helper_focused: bool,
    unfocused_since: Option<Instant>,
    #[cfg(target_os = "macos")]
    focus_requested: bool,
}

impl EmbeddedWebviewFocus {
    pub fn helper_focused(&self) -> bool {
        self.helper_focused
    }

    pub fn set_helper_focused(&mut self, focused: bool) {
        self.helper_focused = focused;
        #[cfg(target_os = "macos")]
        if focused {
            self.focus_requested = false;
        }
    }

    #[cfg(target_os = "macos")]
    pub fn request_activation(&mut self) {
        self.focus_requested = true;
    }

    #[cfg(target_os = "macos")]
    pub fn take_activation_request(&mut self, main_focused: bool) -> bool {
        main_focused && std::mem::take(&mut self.focus_requested)
    }

    pub fn can_show(&mut self, main_focused: bool, visible: bool) -> bool {
        if main_focused || self.helper_focused {
            self.unfocused_since = None;
            return main_focused || visible;
        }
        visible
            && self.unfocused_since.get_or_insert_with(Instant::now).elapsed()
                < Duration::from_millis(250)
    }
}

pub trait BrowserProcess: Send {
    #[cfg(target_os = "macos")]
    fn pid(&self) -> Option<u32> {
        None
    }

    fn write_protocol(&mut self, bytes: &[u8]) -> io::Result<()>;
    fn take_events(&mut self) -> Vec<WorkBrowserEvent>;
    fn is_running(&mut self) -> io::Result<bool>;
    fn terminate(&mut self) -> io::Result<()>;
    fn terminate_now(&mut self) -> io::Result<()>;
}

struct ChildBrowserProcess {
    child: Option<Child>,
    reap: mpsc::Sender<Child>,
    stdin: std::sync::Arc<std::sync::Mutex<ChildStdin>>,
    events: Receiver<WorkBrowserEvent>,
}

impl BrowserProcess for ChildBrowserProcess {
    #[cfg(target_os = "macos")]
    fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    fn write_protocol(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut pipe = self.stdin.lock().map_err(|_| io::Error::other("browser pipe unavailable"))?;
        pipe.write_all(bytes)?;
        pipe.flush()
    }

    fn take_events(&mut self) -> Vec<WorkBrowserEvent> {
        self.events.try_iter().collect()
    }

    fn is_running(&mut self) -> io::Result<bool> {
        let Some(child) = self.child.as_mut() else { return Ok(false) };
        child.try_wait().map(|status| status.is_none())
    }

    fn terminate(&mut self) -> io::Result<()> {
        let Some(child) = self.child.as_mut() else { return Ok(()) };
        if child.try_wait()?.is_none() {
            child.kill()?;
        }
        let _ = child.wait();
        Ok(())
    }

    fn terminate_now(&mut self) -> io::Result<()> {
        let Some(mut child) = self.child.take() else { return Ok(()) };
        let result = match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => child.kill(),
            Err(error) => Err(error),
        };
        // Shutdown must not wait on the UI thread or write to a blocked pipe.
        let _ = self.reap.send(child);
        result
    }
}

#[derive(Default)]
pub struct WorkBrowserController {
    #[cfg(target_os = "macos")]
    pub gateway: Option<crate::browser_vault::Gateway>,
    process: Option<Box<dyn BrowserProcess>>,
    #[cfg(target_os = "macos")]
    browser_group: Vec<u32>,
    last_bounds: Option<WebviewBounds>,
    visible: bool,
    always_on_top: bool,
    focus: EmbeddedWebviewFocus,
    locale: config_ui::DesktopLocale,
}

impl fmt::Debug for WorkBrowserController {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkBrowserController")
            .field("has_process", &self.process.is_some())
            .field("last_bounds", &self.last_bounds)
            .field("visible", &self.visible)
            .field("always_on_top", &self.always_on_top)
            .finish()
    }
}

fn locale_code(locale: config_ui::DesktopLocale) -> &'static str {
    match locale {
        config_ui::DesktopLocale::SimplifiedChinese => "zh-CN",
        config_ui::DesktopLocale::TraditionalChinese => "zh-TW",
        config_ui::DesktopLocale::English => "en",
    }
}

impl WorkBrowserController {
    pub fn set_locale(&mut self, locale: config_ui::DesktopLocale) -> Result<(), String> {
        if self.locale == locale {
            return Ok(());
        }
        if self.has_running_child() {
            self.send_command(&format!("locale {}", locale_code(locale)))?;
        }
        self.locale = locale;
        Ok(())
    }

    pub fn ensure_started(&mut self, target: &str, bounds: WebviewBounds) -> Result<bool, String> {
        let locale = self.locale;
        #[cfg(target_os = "macos")]
        let gateway = self.gateway;
        self.ensure_started_with(target, bounds, |launch| spawn_embedded_webview(launch, locale,
            #[cfg(target_os = "macos")] gateway,
        ))
    }

    pub fn ensure_started_with<F>(
        &mut self,
        target: &str,
        bounds: WebviewBounds,
        spawn: F,
    ) -> Result<bool, String>
    where
        F: FnOnce(&WorkBrowserLaunch) -> Result<Box<dyn BrowserProcess>, String>,
    {
        if self.has_running_child() {
            return Ok(false);
        }
        self.process = None;
        self.visible = false;
        self.focus = EmbeddedWebviewFocus::default();

        let target = normalize_navigation_url(target)?;
        let launch = WorkBrowserLaunch { target, bounds };
        self.process = Some(spawn(&launch)?);
        #[cfg(target_os = "macos")]
        self.browser_group.clear();
        self.last_bounds = Some(bounds);
        self.always_on_top = true;
        Ok(true)
    }

    pub fn has_running_child(&mut self) -> bool {
        let Some(process) = self.process.as_mut() else {
            return false;
        };
        match process.is_running() {
            Ok(true) => true,
            Ok(false) | Err(_) => {
                self.process = None;
                self.visible = false;
                self.always_on_top = false;
                false
            }
        }
    }

    pub fn navigate(&mut self, target: &str) -> Result<(), String> {
        let target = normalize_navigation_url(target)?;
        self.send_command(&format!("navigate {target}"))
    }

    pub fn back(&mut self) -> Result<(), String> {
        self.send_command("back")
    }

    pub fn forward(&mut self) -> Result<(), String> {
        self.send_command("forward")
    }

    pub fn reload(&mut self) -> Result<(), String> {
        self.send_command("reload")
    }

    pub fn take_latest_navigation_url(&mut self) -> Option<String> {
        self.take_page_update().address
    }

    pub(crate) fn take_page_update(&mut self) -> WorkBrowserPageUpdate {
        let mut latest = WorkBrowserPageUpdate::default();
        let Some(process) = self.process.as_mut() else { return latest };
        for event in process.take_events() {
            match event {
                WorkBrowserEvent::NavigationChanged(url) => {
                    if let Ok(url) = normalize_navigation_url(&url) {
                        latest.address = Some(url);
                    }
                }
                WorkBrowserEvent::DocumentTitleChanged(title) => latest.title = Some(title),
                WorkBrowserEvent::DownloadFinished(success) => latest.download_finished = Some(success),
                WorkBrowserEvent::Focused(focused) => {
                    self.focus.set_helper_focused(self.visible && focused);
                }
                #[cfg(target_os = "macos")]
                WorkBrowserEvent::FocusRequested => {
                    if self.visible {
                        self.focus.request_activation();
                    }
                }
            }
        }
        latest
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn is_focused(&self) -> bool {
        self.visible && self.focus.helper_focused
    }

    #[cfg(target_os = "macos")]
    pub fn visible_pid(&self) -> Option<u32> {
        self.process.as_ref().filter(|_| self.visible)?.pid()
    }

    #[cfg(target_os = "macos")]
    pub fn sync_browser_group(&mut self, pids: &[u32]) -> Result<(), String> {
        if !self.visible || self.browser_group == pids {
            return Ok(());
        }
        self.send_command(&browser_group_command(pids))?;
        self.browser_group = pids.to_vec();
        Ok(())
    }

    pub fn can_show(&mut self, main_focused: bool) -> bool {
        self.focus.can_show(main_focused, self.visible)
    }

    #[cfg(target_os = "macos")]
    pub fn activate_if_requested(&mut self, main_focused: bool) {
        if self.visible
            && self.focus.take_activation_request(main_focused)
            && let Some(pid) = self.process.as_ref().and_then(|process| process.pid())
        {
            activate_webview(pid);
        }
    }

    pub fn sync_bounds(&mut self, bounds: WebviewBounds) -> Result<(), String> {
        if self.last_bounds == Some(bounds) {
            return Ok(());
        }
        self.send_command(&format!("move {} {}", bounds.x, bounds.y))?;
        self.send_command(&format!("resize {} {}", bounds.width, bounds.height))?;
        self.last_bounds = Some(bounds);
        Ok(())
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<(), String> {
        if self.visible == visible {
            return Ok(());
        }
        self.send_command(if visible { "show" } else { "hide" })?;
        self.visible = visible;
        if !visible {
            self.focus = EmbeddedWebviewFocus::default();
            #[cfg(target_os = "macos")]
            self.browser_group.clear();
        }
        Ok(())
    }

    pub fn hide(&mut self) -> Result<(), String> {
        let result = self.set_visible(false);
        if result.is_err() {
            self.shutdown();
        }
        result
    }

    pub fn set_always_on_top(&mut self, always_on_top: bool) -> Result<(), String> {
        if self.always_on_top == always_on_top {
            return Ok(());
        }
        self.send_command(if always_on_top { "raise" } else { "lower" })?;
        self.always_on_top = always_on_top;
        Ok(())
    }

    pub fn close(&mut self) -> Result<(), String> {
        let Some(mut process) = self.process.take() else {
            self.visible = false;
            self.last_bounds = None;
            self.always_on_top = false;
            return Ok(());
        };
        let protocol_result = process
            .write_protocol(b"close\n")
            .map_err(|error| format!("关闭 WebView 失败: {error}"));
        let terminate_result =
            process.terminate().map_err(|error| format!("终止 WebView 失败: {error}"));
        self.visible = false;
        self.last_bounds = None;
        self.always_on_top = false;
        protocol_result.and(terminate_result)
    }

    pub fn shutdown(&mut self) {
        if let Some(mut process) = self.process.take() {
            let _ = process.terminate_now();
        }
        self.visible = false;
        self.last_bounds = None;
        self.always_on_top = false;
    }

    fn send_command(&mut self, command: &str) -> Result<(), String> {
        let process = self.process.as_mut().ok_or_else(|| "内置浏览器进程尚未启动".to_string())?;
        let mut line = String::with_capacity(command.len() + 1);
        line.push_str(command);
        line.push('\n');
        process
            .write_protocol(line.as_bytes())
            .map_err(|error| format!("写入内置浏览器控制命令失败: {error}"))
    }
}

impl Drop for WorkBrowserController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(target_os = "macos")]
pub fn browser_group_command(pids: &[u32]) -> String {
    let mut command = String::from("browser-group");
    for pid in pids {
        command.push(' ');
        command.push_str(&pid.to_string());
    }
    command
}

#[cfg(target_os = "macos")]
pub fn activate_webview(pid: u32) {
    use objc2::runtime::NSObjectProtocol;
    use objc2::{MainThreadMarker, sel};
    use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSRunningApplication};

    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    if !app.isActive() {
        return;
    }
    let Some(helper) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)
    else {
        return;
    };

    let options = if app.respondsToSelector(sel!(yieldActivationToApplication:)) {
        app.yieldActivationToApplication(&helper);
        NSApplicationActivationOptions::empty()
    } else {
        #[allow(deprecated)]
        NSApplicationActivationOptions::ActivateIgnoringOtherApps
    };
    let _ = helper.activateWithOptions(options);
}

pub fn work_browser_bounds(layout: WorkBrowserLayout) -> Option<WebviewBounds> {
    let values = [
        layout.window_x,
        layout.window_y,
        layout.window_width,
        layout.window_height,
        layout.work_sidebar_width,
        layout.work_divider_width,
        layout.top_bar_height,
        layout.resource_header_height,
        layout.horizontal_inset,
        layout.bottom_inset,
        layout.split_ratio,
    ];
    if values.iter().any(|value| !value.is_finite())
        || (!layout.resource_fullscreen && layout.window_width <= layout.work_sidebar_width)
        || layout.window_height <= layout.top_bar_height + layout.resource_header_height
    {
        return None;
    }

    let sidebar_offset = if layout.resource_fullscreen { 0.0 } else { layout.work_sidebar_width };
    let work_width = layout.window_width - sidebar_offset;
    let resource_offset = if layout.resource_fullscreen || layout.resource_half_fullscreen {
        0.0
    } else {
        let content_width = work_width - layout.work_divider_width;
        if content_width < 1.0 {
            return None;
        }
        content_width * layout.split_ratio.clamp(0.25, 0.75) + layout.work_divider_width
    };
    let resource_width = work_width - resource_offset;
    let width = resource_width - layout.horizontal_inset * 2.0;
    let height = layout.window_height
        - layout.top_bar_height
        - layout.resource_header_height
        - layout.bottom_inset;
    if width < 1.0 || height < 1.0 {
        return None;
    }

    Some(WebviewBounds {
        x: (layout.window_x + sidebar_offset + resource_offset + layout.horizontal_inset).round()
            as i32,
        y: (layout.window_y + layout.top_bar_height + layout.resource_header_height).round() as i32,
        width: width.round() as u32,
        height: height.round() as u32,
    })
}

pub fn work_browser_surface_visible(surface: WorkBrowserSurface) -> bool {
    surface.project_screen
        && surface.browser_resource
        && surface.resources_visible
        && !surface.system_settings_open
        && !surface.chat_fullscreen
        && !surface.chat_half_fullscreen
}

pub fn normalize_navigation_url(input: &str) -> Result<String, String> {
    let trimmed = input.trim().trim_matches(['`', '"', '\'']).trim();
    if trimmed.is_empty() {
        return Err("浏览器地址不能为空".to_string());
    }
    if trimmed.chars().any(|character| character.is_whitespace() || character.is_control()) {
        return Err("浏览器地址不能包含空白或控制字符".to_string());
    }

    let target =
        if trimmed.contains("://") { trimmed.to_string() } else { format!("https://{trimmed}") };
    let Some((scheme, remainder)) = target.split_once("://") else {
        return Err("浏览器地址缺少有效协议".to_string());
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err("内置浏览器仅允许 http 或 https 地址".to_string());
    }
    let authority =
        remainder.split_once(['/', '?', '#']).map_or(remainder, |(authority, _)| authority);
    if authority.rsplit('@').next().is_none_or(str::is_empty) {
        return Err("浏览器地址缺少主机名".to_string());
    }
    Ok(target)
}

pub fn webview_helper_candidates() -> Vec<PathBuf> {
    if let Some(helper) = std::env::var_os("SHIJU_RELAX_WEBVIEW_HELPER") {
        return vec![PathBuf::from(helper)];
    }
    webview_helper_candidates_from(std::env::current_exe().ok().as_deref())
}

fn webview_helper_candidates_from(current_exe: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = current_exe.and_then(Path::parent) {
        candidates.push(path.join(WEBVIEW_HELPER_NAME));
    }
    if let Some(root) = current_exe.and_then(|path| {
        path.ancestors()
            .find(|dir| dir.ends_with("target") || dir.ends_with("target-dir"))?
            .parent()
    }) {
        for profile_dir in
            ["target-dir/debug", "target-dir/release", "target/release", "target/debug"]
        {
            let candidate = root.join(profile_dir).join(WEBVIEW_HELPER_NAME);
            if !candidates.contains(&candidate) {
                candidates.push(candidate);
            }
        }
    }
    candidates.push(PathBuf::from(WEBVIEW_HELPER_NAME));
    candidates
}

fn embedded_launch_args(launch: &WorkBrowserLaunch) -> Vec<String> {
    vec![
        launch.target.clone(),
        "--mode=embedded".to_string(),
        format!("--width={}", launch.bounds.width),
        format!("--height={}", launch.bounds.height),
        format!("--x={}", launch.bounds.x),
        format!("--y={}", launch.bounds.y),
    ]
}

fn spawn_embedded_webview(
    launch: &WorkBrowserLaunch,
    locale: config_ui::DesktopLocale,
    #[cfg(target_os = "macos")] gateway: Option<crate::browser_vault::Gateway>,
) -> Result<Box<dyn BrowserProcess>, String> {
    let mut args = embedded_launch_args(launch);
    args.push(format!("--locale={}", locale_code(locale)));
    let mut failures = Vec::new();
    for candidate in webview_helper_candidates() {
        let mut command = Command::new(&candidate);
        command.args(&args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        match command.spawn() {
            Ok(mut child) => {
                let Some(stdin) = child.stdin.take() else {
                    let _ = child.kill();
                    let _ = child.wait();
                    failures.push(format!("{}: 无法获取标准输入", candidate.display()));
                    continue;
                };
                let Some(stdout) = child.stdout.take() else {
                    let _ = child.kill();
                    let _ = child.wait();
                    failures.push(format!("{}: 无法获取标准输出", candidate.display()));
                    continue;
                };
                let stdin = std::sync::Arc::new(std::sync::Mutex::new(stdin));
                #[cfg(target_os = "macos")]
                let vault = crate::browser_vault::start(gateway, stdin.clone());
                let (event_tx, event_rx) = mpsc::channel();
                let (reap, killed) = mpsc::channel::<Child>();
                let reader =
                    thread::Builder::new().name("vw-webview-events".to_string()).spawn(move || {
                        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                            #[cfg(target_os = "macos")]
                            if let Some(request) = line.strip_prefix("browser-vault ") {
                                if let Some(vault) = &vault {
                                    let _ = vault.try_send(request.to_owned());
                                }
                                continue;
                            }
                            let Some(event) = parse_webview_event(&line) else {
                                continue;
                            };
                            if event_tx.send(event).is_err() {
                                break;
                            }
                        }
                        // Forced shutdown hands us the process after signaling it.
                        // A normal close waits synchronously and drops the sender.
                        if let Ok(mut child) = killed.recv() {
                            let _ = child.wait();
                        }
                    });
                if let Err(error) = reader {
                    let _ = child.kill();
                    let _ = child.wait();
                    failures
                        .push(format!("{}: 无法启动事件读取线程: {error}", candidate.display()));
                    continue;
                }
                return Ok(Box::new(ChildBrowserProcess {
                    child: Some(child),
                    reap,
                    stdin,
                    events: event_rx,
                }));
            }
            Err(error) => failures.push(format!("{}: {error}", candidate.display())),
        }
    }

    Err(format!("无法启动 vw-webview 辅助程序：{}", failures.join("；")))
}

fn parse_webview_event(line: &str) -> Option<WorkBrowserEvent> {
    if let Some(success) = line.strip_prefix("webview-download-finished ") {
        return success.parse().ok().map(WorkBrowserEvent::DownloadFinished);
    }
    #[cfg(target_os = "macos")]
    if line == "shiju-app-focus-requested" {
        return Some(WorkBrowserEvent::FocusRequested);
    }
    if let Some(focused) = line.strip_prefix("embedded-webview-focus ") {
        return focused.parse().ok().map(WorkBrowserEvent::Focused);
    }
    if let Some(payload) = line.strip_prefix(TITLE_EVENT_PREFIX) {
        return serde_json::from_str(payload).ok().map(WorkBrowserEvent::DocumentTitleChanged);
    }
    let payload = line.strip_prefix(NAVIGATION_EVENT_PREFIX)?;
    let url = serde_json::from_str::<String>(payload).ok()?;
    Some(WorkBrowserEvent::NavigationChanged(url))
}

#[cfg(test)]
#[path = "webview_runtime_tests.rs"]
mod work_browser_controller_tests;
