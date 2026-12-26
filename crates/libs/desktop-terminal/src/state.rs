#[cfg(not(target_arch = "wasm32"))]
use iced::widget::pane_grid::{Direction, Pane};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
mod spawn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalTheme {
    System,
}

impl std::fmt::Display for TerminalTheme {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TerminalTheme::System => write!(f, "跟随系统"),
        }
    }
}

use crate::TerminalTab;
#[cfg(not(target_arch = "wasm32"))]
use crate::panes;

#[cfg(not(target_arch = "wasm32"))]
fn color_channel_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(not(target_arch = "wasm32"))]
fn to_hex(color: iced::Color) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        color_channel_to_u8(color.r),
        color_channel_to_u8(color.g),
        color_channel_to_u8(color.b)
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn build_palette(theme: &iced::Theme) -> iced_term::ColorPalette {
    let mut p = iced_term::ColorPalette::default();
    let palette = theme.extended_palette();
    let base = palette.background.base.color;
    let text = palette.background.base.text;
    let weak = palette.background.weak.color;
    let strong = palette.background.strong.color;

    p.background = to_hex(base);
    p.foreground = to_hex(text);
    p.black = to_hex(weak);
    p.white = to_hex(strong);
    p.bright_black = to_hex(weak.scale_alpha(0.85));
    p.bright_white = to_hex(strong.scale_alpha(0.85));

    p.red = to_hex(palette.danger.base.color);
    p.bright_red = to_hex(palette.danger.strong.color);
    p.green = to_hex(palette.success.base.color);
    p.bright_green = to_hex(palette.success.strong.color);
    p.yellow = to_hex(palette.warning.base.color);
    p.bright_yellow = to_hex(palette.warning.strong.color);
    p.blue = to_hex(palette.primary.base.color);
    p.bright_blue = to_hex(palette.primary.strong.color);
    p.magenta = to_hex(palette.secondary.base.color);
    p.bright_magenta = to_hex(palette.secondary.strong.color);
    p.cyan = to_hex(palette.secondary.base.color);
    p.bright_cyan = to_hex(palette.secondary.strong.color);

    p
}

#[cfg(target_arch = "wasm32")]
pub fn build_palette(_theme: &iced::Theme) -> () {
    ()
}

pub fn truncate_terminal_content(c: &mut iced::widget::text_editor::Content) {
    const LIMIT: usize = 4_000;
    let s = c.text();
    if s.len() <= LIMIT {
        return;
    }
    let mut cut = s.len() - LIMIT;
    while cut < s.len() && !s.is_char_boundary(cut) {
        cut += 1;
    }
    let new = s[cut..].to_string();
    *c = iced::widget::text_editor::Content::with_text(&new);
}

pub fn truncate_string_to_limit(s: &str, limit: usize) -> String {
    if s.len() <= limit {
        return s.to_string();
    }
    let mut cut = s.len() - limit;
    while cut < s.len() && !s.is_char_boundary(cut) {
        cut += 1;
    }
    s[cut..].to_string()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn build_font_settings(font_family: &str, font_size: f32) -> iced_term::settings::FontSettings {
    let family = if font_family.trim().is_empty() {
        "JetBrains Mono"
    } else {
        Box::leak(font_family.trim().to_string().into_boxed_str())
    };
    iced_term::settings::FontSettings {
        size: font_size,
        scale_factor: 1.4,
        font_type: iced::Font::with_name(family),
    }
}

#[cfg(not(target_arch = "wasm32"))]
use std::collections::VecDeque;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};

#[cfg(not(target_arch = "wasm32"))]
pub struct TerminalRuntime {
    pub writer: Arc<Mutex<Box<dyn std::io::Write + Send>>>,
    pub output: Arc<Mutex<VecDeque<u8>>>,
    pub child: Arc<Mutex<Box<dyn portable_pty::Child + Send>>>,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn spawn_pty_terminal(
    cwd: Option<&str>,
    #[cfg_attr(windows, allow(unused_variables))] shell_choice: &'static str,
) -> Result<TerminalRuntime, String> {
    use portable_pty::{CommandBuilder, PtySize};
    use std::io::Read;
    use std::path::PathBuf;

    let pty_system = portable_pty::native_pty_system();
    let pair = pty_system
        .openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| e.to_string())?;

    #[cfg(windows)]
    let shell = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
    #[cfg(not(windows))]
    let shell = shell_choice.to_string();

    let mut cmd = CommandBuilder::new(shell);
    if let Some(cwd) = cwd {
        cmd.cwd(PathBuf::from(cwd));
    }

    let child = pair.slave.spawn_command(cmd).map_err(|e| format!("{e:?}"))?;

    drop(pair.slave);

    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

    let output = Arc::new(Mutex::new(VecDeque::new()));
    let out_clone = output.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if let Ok(mut q) = out_clone.lock() {
                        q.extend(buf[..n].iter().copied());
                    }
                }
                Err(_) => break,
            }
        }
    });

    Ok(TerminalRuntime {
        writer: Arc::new(Mutex::new(writer)),
        output,
        child: Arc::new(Mutex::new(child)),
    })
}

pub struct TerminalState<S> {
    pub is_visible: bool,
    pub is_fullscreen: bool,
    standalone: bool,
    resource_group: Option<u64>,
    pub tabs: Vec<TerminalTab>,
    #[cfg(not(target_arch = "wasm32"))]
    pub panes: panes::TerminalPanes,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) parked_groups: std::collections::BTreeMap<u64, panes::TerminalPanes>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) group_order: Vec<u64>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) active_group: u64,
    #[cfg(not(target_arch = "wasm32"))]
    pub dock_group: Option<u64>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) group_names: std::collections::BTreeMap<u64, String>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) group_resources: std::collections::BTreeMap<u64, u64>,
    #[cfg(not(target_arch = "wasm32"))]
    pub group_menu: Option<(u64, iced::Point)>,
    #[cfg(not(target_arch = "wasm32"))]
    pub group_rename: Option<(u64, String)>,
    pub active_id: Option<u64>,
    pub next_id: u64,
    pub height: f32,
    pub is_dragging: bool,
    pub drag_anchor_y: Option<f32>,
    pub drag_start_height: f32,
    pub shell: S,
    pub theme: TerminalTheme,
    pub font_family: String,
    pub font_size: f32,
    pub tab_context_menu_id: Option<u64>,
    pub tab_context_menu_pos: Option<(f32, f32)>,
    #[cfg(not(target_arch = "wasm32"))]
    pub content_menu: Option<(u64, iced::Point)>,
    #[cfg(not(target_arch = "wasm32"))]
    pub content_menu_link: Option<iced_term::ResolvedLink>,
    #[cfg(not(target_arch = "wasm32"))]
    retiring: Vec<iced_term::Terminal>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) deferred_workspace: Option<(std::path::PathBuf, crate::workspace::Workspace)>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) saved_workspace: Option<crate::workspace::Workspace>,
}

impl<S: Copy + Into<&'static str>> TerminalState<S> {
    pub fn toggle_panel(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.content_menu = None;
            self.content_menu_link = None;
        }
        self.set_visible(!self.is_visible);
        if self.is_visible && self.height < 160.0 { self.height = 200.0; }
    }
    pub fn finish_pointer_resize(&mut self) {
        if self.is_dragging { self.is_dragging = false; self.drag_anchor_y = None; }
    }

    pub fn pointer_resize(&mut self, y: f32, window_height: f32) -> bool {
        let Some(anchor) = self.drag_anchor_y else {
            self.drag_anchor_y = Some(y);
            return false;
        };
        let height = (self.drag_start_height + (anchor - y)).max(0.0);
        let max_height = window_height.max(1.0) * 0.8;
        self.height = height.clamp(120.0_f32.min(max_height), max_height);
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn apply_app_theme(&mut self, theme: &iced::Theme) {
        self.apply_theme_palette(theme);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn apply_theme_palette(&mut self, theme: &iced::Theme) {
        let palette = build_palette(theme);
        for tab in &mut self.tabs {
            let _ = tab.term.handle(iced_term::Command::ChangeTheme(Box::new(palette.clone())));
        }
    }
    pub fn blank_with_settings(
        is_visible: bool,
        shell: S,
        theme: TerminalTheme,
        font_family: String,
        font_size: f32,
        height: f32,
    ) -> Self {
        Self {
            is_visible: is_visible && !cfg!(target_arch = "wasm32"),
            is_fullscreen: false,
            standalone: false,
            resource_group: None,
            tabs: vec![],
            #[cfg(not(target_arch = "wasm32"))]
            panes: panes::TerminalPanes::default(),
            #[cfg(not(target_arch = "wasm32"))]
            parked_groups: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            group_order: vec![1],
            #[cfg(not(target_arch = "wasm32"))]
            active_group: 1,
            #[cfg(not(target_arch = "wasm32"))]
            dock_group: None,
            #[cfg(not(target_arch = "wasm32"))]
            group_names: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            group_resources: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            group_menu: None,
            #[cfg(not(target_arch = "wasm32"))]
            group_rename: None,
            active_id: None,
            next_id: 1,
            height,
            is_dragging: false,
            drag_anchor_y: None,
            drag_start_height: 0.0,
            shell,
            theme,
            font_family,
            font_size,
            tab_context_menu_id: None,
            tab_context_menu_pos: None,
            #[cfg(not(target_arch = "wasm32"))]
            content_menu: None,
            #[cfg(not(target_arch = "wasm32"))]
            content_menu_link: None,
            #[cfg(not(target_arch = "wasm32"))]
            retiring: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            deferred_workspace: None,
            #[cfg(not(target_arch = "wasm32"))]
            saved_workspace: None,
        }
    }

    pub fn new(
        is_visible: bool,
        shell: S,
        theme: TerminalTheme,
        font_family: String,
        font_size: f32,
        initial_cwd: Option<std::path::PathBuf>,
    ) -> Self {
        let mut state =
            Self::blank_with_settings(is_visible, shell, theme, font_family, font_size, 200.0);
        if is_visible {
            let _ = state.ensure_default_terminal(initial_cwd);
        }
        state
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn ensure_default_terminal(&mut self, cwd: Option<std::path::PathBuf>) -> bool {
        let restored = self.resume_workspace();
        if !self.panes.is_empty() {
            return restored;
        }
        self.add_terminal(cwd.or_else(|| std::env::current_dir().ok()))
    }

    #[cfg(target_arch = "wasm32")]
    pub fn ensure_default_terminal(&mut self, _cwd: Option<std::path::PathBuf>) -> bool {
        false
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn add_terminal(&mut self, cwd: Option<std::path::PathBuf>) -> bool {
        self.add_terminal_to_pane(self.panes.focused, cwd)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn add_terminal_to_pane(
        &mut self,
        pane: Pane,
        cwd: Option<std::path::PathBuf>,
    ) -> bool {
        let pane = if self.resume_workspace() { self.panes.focused } else { pane };
        if self.panes.grid.get(pane).is_none() {
            return false;
        }
        let tab = self.spawn_interactive_terminal(cwd);
        self.next_id = self.next_id.wrapping_add(1);
        if let Some(tab) = tab {
            self.push_tab(pane, tab);
            true
        } else {
            false
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn spawn_duplicate_of(
        &mut self,
        source_id: u64,
        fallback_cwd: Option<std::path::PathBuf>,
    ) -> Option<TerminalTab> {
        let source = self.tabs.iter().find(|tab| tab.id == source_id)?;
        let shell_program = source.shell_program;
        let custom_title = (!source.default_title).then(|| source.title.clone());
        let cwd = source
            .term
            .working_directory()
            .filter(|dir| dir.is_absolute() && dir.is_dir())
            .or(fallback_cwd);
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let tab = self.spawn_interactive_tab(id, shell_program, cwd.clone()).or_else(|| {
            let default_shell = self.shell.into();
            (shell_program != default_shell)
                .then(|| self.spawn_interactive_tab(id, default_shell, cwd))
                .flatten()
        })?;
        Some(if let Some(title) = custom_title {
            TerminalTab { title, default_title: false, ..tab }
        } else {
            tab
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn duplicate_terminal(
        &mut self,
        source_id: u64,
        fallback_cwd: Option<std::path::PathBuf>,
    ) -> bool {
        if self.panes.tabs_containing(source_id).is_empty() {
            return false;
        }
        let Some(tab) = self.spawn_duplicate_of(source_id, fallback_cwd) else {
            return false;
        };
        let id = tab.id;
        if !self.panes.insert_after(source_id, id) {
            self.retiring.push(tab.term);
            return false;
        }
        self.panes.split_menu = None;
        self.active_id = Some(id);
        self.tabs.push(tab);
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn push_tab(&mut self, pane: Pane, tab: TerminalTab) {
        self.panes.add(pane, tab.id);
        self.panes.split_menu = None;
        self.active_id = Some(tab.id);
        self.tabs.push(tab);
    }

    #[cfg(target_arch = "wasm32")]
    pub fn add_terminal(&mut self, _cwd: Option<std::path::PathBuf>) -> bool {
        false
    }

    #[cfg(target_arch = "wasm32")]
    pub fn add_terminal_with_command(
        &mut self,
        _title: String,
        _cwd: Option<std::path::PathBuf>,
        _command: String,
    ) -> Option<u64> {
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn activate_visible_tab(&mut self, id: u64) -> bool {
        if !self.is_displayed() || !self.panes.is_visible_tab(id) {
            return false;
        }
        self.panes.select(id);
        self.active_id = Some(id);
        true
    }

    pub fn select_terminal(&mut self, id: u64) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.panes.select(id) {
            return false;
        }
        #[cfg(target_arch = "wasm32")]
        if !self.tabs.iter().any(|tab| tab.id == id) {
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.content_menu = None;
            self.content_menu_link = None;
            self.panes.split_menu = None;
        }
        self.active_id = Some(id);
        if !self.is_standalone() && !self.is_resource_tab_visible() {
            self.is_visible = true;
            if self.height < 160.0 {
                self.height = 200.0;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            let font = build_font_settings(&self.font_family, self.font_size);
            let _ = tab.term.handle(iced_term::Command::ChangeFont(font));
        }
        true
    }

    pub fn is_displayed(&self) -> bool {
        self.is_visible || self.is_standalone() || self.is_resource_tab_visible()
    }

    pub fn is_standalone(&self) -> bool {
        self.standalone
    }

    pub fn is_resource_tab_visible(&self) -> bool {
        self.resource_group.is_some()
    }

    pub fn resource_group(&self) -> Option<u64> {
        self.resource_group
    }

    pub fn set_resource_group(&mut self, group: Option<u64>) {
        if self.resource_group == group {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.resource_group == Some(self.active_group) || group == Some(self.active_group) {
            self.reset_view_interaction();
        }
        self.resource_group = group;
    }

    pub fn set_standalone(&mut self, standalone: bool) {
        let standalone = standalone && !cfg!(target_arch = "wasm32");
        if self.standalone == standalone {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if standalone {
            self.resume_workspace();
        }
        self.standalone = standalone;
        self.reset_view_interaction();
    }

    fn reset_view_interaction(&mut self) {
        self.finish_pointer_resize();
        self.tab_context_menu_id = None;
        self.tab_context_menu_pos = None;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.panes.instance = iced::widget::Id::unique();
            self.panes.split_menu = None;
            self.group_menu = None;
            self.group_rename = None;
            self.content_menu = None;
            self.content_menu_link = None;
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        if visible {
            self.resume_workspace();
        }
        self.is_visible = visible && !cfg!(target_arch = "wasm32");
        if !self.is_visible {
            self.set_fullscreen(false);
        }
    }

    pub fn set_fullscreen(&mut self, fullscreen: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.panes.split_menu = None;
            self.group_menu = None;
            self.group_rename = None;
        }
        if self.is_fullscreen == fullscreen {
            return;
        }
        self.is_fullscreen = fullscreen;
        self.is_dragging = false;
        self.drag_anchor_y = None;
        self.tab_context_menu_id = None;
        self.tab_context_menu_pos = None;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.content_menu = None;
            self.content_menu_link = None;
        }
    }

    pub fn close_terminal(&mut self, id: u64) -> bool {
        if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
            let tab = self.tabs.remove(pos);
            #[cfg(not(target_arch = "wasm32"))]
            if self.content_menu.is_some_and(|(menu_id, _)| menu_id == id) {
                self.content_menu = None;
                self.content_menu_link = None;
            }
            if self.tab_context_menu_id == Some(id) {
                self.tab_context_menu_id = None;
                self.tab_context_menu_pos = None;
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.active_id = self.panes.remove(id);
                for panes in self.parked_groups.values_mut() {
                    panes.remove(id);
                }
            }
            #[cfg(target_arch = "wasm32")]
            if self.active_id == Some(id) {
                self.active_id = self.tabs.first().map(|t| t.id);
            }
            #[cfg(not(target_arch = "wasm32"))]
            self.retiring.push(tab.term);
            if self.tabs.is_empty() && !self.is_standalone() {
                self.set_fullscreen(false);
            }
            #[cfg(target_arch = "wasm32")]
            let _ = tab;
            true
        } else {
            false
        }
    }

    pub fn absorb_replaced(&mut self, old: Self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.retiring.extend(old.retiring);
            self.retiring.extend(old.tabs.into_iter().map(|tab| tab.term));
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = old;
        }
    }

    pub fn has_retired(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            !self.retiring.is_empty()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    /// Inactive projects have no event subscription. Only discard shells whose
    /// backend already received an exit event, never a live background job.
    pub fn reap_inactive(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            let exited: Vec<_> = self.tabs.iter()
                .filter(|tab| tab.term.local_process_exited())
                .map(|tab| tab.id)
                .collect();
            for id in exited {
                self.close_terminal(id);
            }
        }
        self.reap_retired();
    }

    pub fn reap_retired(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.retiring.clear();
    }

    pub fn start_rename(&mut self, id: u64) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.edit_title = Some(tab.title.clone());
        }
    }

    pub fn update_rename(&mut self, id: u64, new_title: String) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.edit_title = Some(new_title);
        }
    }

    pub fn save_rename(&mut self, id: u64) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
            && let Some(new) = tab.edit_title.take()
        {
            let name = new.trim().to_string();
            if !name.is_empty() {
                tab.title = name;
            }
        }
    }

    pub fn cancel_rename(&mut self, id: u64) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.edit_title = None;
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_font_size(&mut self, size: f32) {
        self.font_size = size;
        let fs = build_font_settings(&self.font_family, self.font_size);
        for tab in &mut self.tabs {
            let _ = tab.term.handle(iced_term::Command::ChangeFont(fs.clone()));
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn set_font_size(&mut self, size: f32) {
        self.font_size = size;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_font_family(&mut self, family: String) {
        self.font_family = family;
        let fs = build_font_settings(&self.font_family, self.font_size);
        for tab in &mut self.tabs {
            let _ = tab.term.handle(iced_term::Command::ChangeFont(fs.clone()));
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn set_font_family(&mut self, family: String) {
        self.font_family = family;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_theme(&mut self, theme: TerminalTheme) {
        self.theme = theme;
    }

    #[cfg(target_arch = "wasm32")]
    pub fn set_theme(&mut self, theme: TerminalTheme) {
        self.theme = theme;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn apply_palette(&mut self, palette: iced_term::ColorPalette) {
        for tab in &mut self.tabs {
            let _ = tab.term.handle(iced_term::Command::ChangeTheme(Box::new(palette.clone())));
        }
    }
}

impl<S: Copy + Default + Into<&'static str>> Default for TerminalState<S> {
    fn default() -> Self {
        let settings = config_ui::AppSystemSettingsConfig::default();
        Self::blank_with_settings(
            false,
            S::default(),
            TerminalTheme::System,
            settings.terminal_font_family,
            settings.terminal_font_size,
            200.0,
        )
    }
}

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod terminal_tests;

#[cfg(not(target_arch = "wasm32"))]
mod split;
#[cfg(not(target_arch = "wasm32"))]
pub use split::SplitError;

impl TerminalState<crate::shell::Shell> {
    pub fn with_system_settings(is_visible: bool, system: &config_ui::AppSystemSettingsConfig) -> Self {
        let shell = crate::Shell::from_config(&system.terminal_shell);
        Self::new(is_visible, shell, TerminalTheme::System, system.terminal_font_family.clone(), system.terminal_font_size, None)
    }
}

impl TerminalState<crate::shell::Shell> {
    pub fn set_system_shell(&mut self, shell: &str) {
        self.shell = crate::Shell::from_config(shell);
    }
}
