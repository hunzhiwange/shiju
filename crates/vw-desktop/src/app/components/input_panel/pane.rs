use crate::app::App;
use crate::app::state::SessionRuntimeState;
use desktop_chat_view::panel::PanelPhase;
use desktop_session::message::chat::input::popovers::ComposerScene;
use iced::widget::text_editor;

/// All session-dependent inputs for one visible composer. A parked chat can
/// have no runtime yet, in which case the active editor is never a fallback.
#[derive(Clone, Copy)]
pub(crate) struct ComposerPane<'a> {
    pub session: Option<&'a str>,
    pub runtime: Option<&'a SessionRuntimeState>,
    pub project: Option<&'a str>,
    pub scene: ComposerScene,
    pub category: Option<usize>,
    pub phase: PanelPhase,
    pub focused: bool,
}

impl<'a> ComposerPane<'a> {
    pub(crate) fn active(app: &'a App) -> Self {
        let popovers = &app.session_state.input_popovers;
        Self {
            session: app.session_state.active_session_id.as_deref(),
            runtime: app.current_session_runtime_ref(),
            project: app.navigation_tabs.project_path.as_deref(),
            scene: popovers.scene,
            category: popovers.category,
            phase: crate::app::components::chat_panel::phase(app),
            focused: true,
        }
    }

    pub(crate) fn editor(self, app: &'a App) -> &'a text_editor::Content {
        if let Some(runtime) = self.runtime {
            &runtime.input_editor
        } else if self.focused {
            &app.session_state.input_editor
        } else {
            &app.main_tabs.empty_chat_editor
        }
    }

    pub(crate) fn files(self, app: &'a App) -> &'a [String] {
        if self.focused {
            &app.session_state.files
        } else {
            self.runtime.and_then(|r| r.parked_input_files.as_deref()).unwrap_or_default()
        }
    }

    pub(crate) fn git_context(self, app: &App) -> bool {
        self.project == app.navigation_tabs.project_path.as_deref()
            && app.workspace_state.project_is_git_repo
    }
}
