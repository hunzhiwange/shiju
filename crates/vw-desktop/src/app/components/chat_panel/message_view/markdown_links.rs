use crate::app::{App, Message};
use desktop_chat_view::message_view::workspace_links as local;
pub(super) use local::LinkTarget;
#[cfg(not(target_arch = "wasm32"))]
use crate::app::chat_image_preview::{Source, display_handle, open};
use std::borrow::Cow;
#[derive(Clone, Default)]
pub(super) struct WorkspaceLinks<'a>(local::WorkspaceLinks<'a>);
impl<'a> WorkspaceLinks<'a> {
    pub(super) fn new(app: &'a App, session_id: Option<&str>) -> Self {
        let project = app.navigation_tabs.project_path.as_deref();
        let directory = session_id
            .and_then(|id| app.known_session_directory(id))
            .filter(|path| !path.is_empty())
            .map(Cow::Owned)
            .or_else(|| project.map(Cow::Borrowed));
        let index = directory
            .as_deref()
            .and_then(|path| app.workspace_state.file_tree_model_cache.get_key_value(path))
            .or_else(|| app.workspace_state.file_tree_model_cache.get_key_value(project?))
            .map(|(root, tree)| (root.as_str(), tree));
        Self(local::WorkspaceLinks::new(directory, index))
    }

    pub(super) fn visible_target(&self, target: &LinkTarget) -> Option<LinkTarget> {
        self.0.visible_target(target)
    }
    pub(super) fn open(
        &self,
        target: LinkTarget,
        _session_id: Option<&str>,
        _sequence: Option<u64>,
        _video_enabled: bool,
    ) -> Message {
        let effect = self.0.open(target);
        #[cfg(target_os = "macos")]
        if _video_enabled
            && let local::LinkEffect::OpenChatPath(path) = &effect
            && let Some(source) = _sequence.and_then(|seq| crate::app::chat_video::Source::file(path.clone(), seq))
        {
            return crate::app::chat_video::event(crate::app::chat_video::Event::Open(source));
        }
        match effect {
            #[cfg(not(target_arch = "wasm32"))]
            local::LinkEffect::OpenChatPath(path)
                if desktop_chat_view::message_view::markdown_links::is_raster_image_path(&path) =>
            {
                open(image_source(path, _session_id, _sequence))
            }
            effect => crate::app::message::preview::markdown_link_message(effect),
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn inline_video<'view>(
        &self,
        app: &App,
        target: &LinkTarget,
        sequence: u64,
    ) -> Option<iced::Element<'view, Message>> {
        let local::LinkEffect::OpenChatPath(path) = self.0.open(self.visible_target(target)?) else {
            return None;
        };
        crate::app::chat_video::view(app, &crate::app::chat_video::Source::file(path, sequence)?)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn thumbnail(
        &self,
        app: &App,
        target: &LinkTarget,
        session_id: Option<&str>,
        sequence: u64,
    ) -> Option<iced::Element<'static, Message>> {
        use desktop_ui_controls::system_settings_common::rounded_action_btn_style;
        use desktop_ui_controls::tooltip::tooltip_dark_style;
        use iced::widget::{button, image, text, tooltip};

        let LinkTarget::File(_) = target else { return None };
        let local::LinkEffect::OpenChatPath(path) = self.0.open(target.clone()) else {
            return None;
        };
        let source = image_source(path.clone(), session_id, Some(sequence));
        let handle = display_handle(app, &source)?;
        let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
        let tile = button(image(handle).width(112).height(78).border_radius(8))
            .padding(5)
            .style(rounded_action_btn_style)
            .on_press(open(source));
        let preview = tooltip(tile, text(i18n.__("预览图片")).size(12), tooltip::Position::Top)
            .gap(6)
            .padding(6)
            .style(tooltip_dark_style)
            .snap_within_viewport(true);
        Some(desktop_chat_tools::card_input::file_menu_area(preview, path, |request| {
            Message::Chat(Box::new(crate::app::message::ChatMessage::OpenFileMenu(request)))
        }))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn image_source(path: String, session_id: Option<&str>, sequence: Option<u64>) -> Source {
    Source::Message {
        path,
        session_id: session_id.map(str::to_owned),
        message_key: sequence.map(|sequence| format!("seq:{sequence}:markdown")),
    }
}
