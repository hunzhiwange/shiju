use crate::presentation::WorkResourceMode;
use std::collections::HashSet;
#[derive(Debug, Clone)]
pub enum Message {
    WorkResourceModeSelected(WorkResourceMode),
    ToggleDiffPanel,
    FileManagerPanelVisible(bool),
    WorkResourceFullscreenToggled,
    WorkResourceHalfFullscreenToggled,
    WorkSpaceToggled(String),
    WorkSplitRatioChanged(f32),
}
#[derive(Default)]
pub struct State {
    pub code_resource_mode: WorkResourceMode,
    pub work_resource_mode: WorkResourceMode,
    pub work_resources_visible: bool,
    pub work_show_diff: bool,
    pub work_show_file_manager: bool,
    pub dragging_work_split: bool,
    pub work_split_drag_anchor_x: Option<f32>,
    pub work_resource_fullscreen: bool,
    pub work_resource_half_fullscreen: bool,
    pub work_split_ratio: f32,
    pub work_chat_fullscreen: bool,
    pub work_chat_half_fullscreen: bool,
    pub work_expanded_spaces: HashSet<String>,
}
const MIN_WORK_SPLIT_RATIO: f32 = 0.25;
const MAX_WORK_SPLIT_RATIO: f32 = 0.75;

impl State {
    pub fn resources_showing(&self) -> bool {
        self.work_resources_visible && !self.work_chat_fullscreen && !self.work_chat_half_fullscreen
    }

    pub fn show_workspace_files(&mut self) {
        self.work_show_diff = true;
        self.work_show_file_manager = true;
        self.update_workspace_files();
    }

    fn update_workspace_files(&mut self) {
        self.work_resource_mode = WorkResourceMode::WorkspaceFiles;
        self.work_resources_visible = self.work_show_diff || self.work_show_file_manager;
        if self.work_resources_visible {
            self.work_chat_fullscreen = false;
            self.work_chat_half_fullscreen = false;
        } else {
            self.dragging_work_split = false;
            self.work_split_drag_anchor_x = None;
            self.work_resource_fullscreen = false;
            self.work_resource_half_fullscreen = false;
        }
    }
}

pub fn update(app: &mut State, message: Message) {
    match message {
        Message::WorkResourceModeSelected(WorkResourceMode::WorkspaceFiles) => {
            app.show_workspace_files();
        }
        Message::WorkResourceModeSelected(mode) => {
            app.work_resource_mode = mode;
            app.work_resources_visible = true;
        }
        Message::ToggleDiffPanel => {
            app.work_show_diff = !(app.resources_showing()
                && app.work_resource_mode == WorkResourceMode::WorkspaceFiles
                && app.work_show_diff);
            app.update_workspace_files();
        }
        Message::FileManagerPanelVisible(visible) => {
            app.work_show_file_manager = visible;
            app.update_workspace_files();
        }
        Message::WorkSplitRatioChanged(ratio) if ratio.is_finite() => {
            app.work_split_ratio = ratio.clamp(MIN_WORK_SPLIT_RATIO, MAX_WORK_SPLIT_RATIO);
        }
        Message::WorkResourceFullscreenToggled => {
            app.work_resource_fullscreen = !app.work_resource_fullscreen;
            app.work_resource_half_fullscreen = false;
            if app.work_resource_fullscreen {
                app.work_chat_fullscreen = false;
                app.work_chat_half_fullscreen = false;
            }
        }
        Message::WorkResourceHalfFullscreenToggled => {
            app.work_resource_half_fullscreen = !app.work_resource_half_fullscreen;
            app.work_resource_fullscreen = false;
            if app.work_resource_half_fullscreen {
                app.work_chat_fullscreen = false;
                app.work_chat_half_fullscreen = false;
            }
        }
        Message::WorkSpaceToggled(project_path)
            if !app.work_expanded_spaces.insert(project_path.clone()) =>
        {
            app.work_expanded_spaces.remove(&project_path);
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "work_workspace_tests.rs"]
mod tests;
