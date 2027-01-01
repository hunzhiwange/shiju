use crate::app::message::PreviewMessage;
use crate::app::{App, Message};
use desktop_editor::components::preview_panel::view::{
    ContentMessage,
    content::{self, ContentTab},
    markdown_content,
};
use iced::widget::text_editor;
use iced::{Element, Length};

#[cfg(test)]
pub fn build_content_base(app: &App) -> Element<'_, Message> {
    let pane = if let Some(path) = crate::app::resource_tabs::active_file_path(app) {
        super::Pane::file(app, path, true)
    } else if app.navigation_tabs.screen == crate::app::Screen::Preview {
        super::Pane::standalone(app)
    } else {
        super::Pane::project(app)
    };
    for_pane(app, pane)
}

pub(super) fn for_pane<'a>(app: &'a App, pane: super::Pane<'a>) -> Element<'a, Message> {
    if pane.standalone && pane.tabs.is_empty() {
        let editor = text_editor(&app.preview_state.blank_editor)
            .height(Length::Fill)
            .size(app.preview_state.current_font_size)
            .on_action(|action| Message::Preview(Box::new(PreviewMessage::BlankEditorAction(action))));
        return desktop_ui_controls::selectable_text::with_text_area_menu(
            desktop_i18n::I18n::new(app.general_settings.desktop_locale),
            &app.preview_state.blank_editor,
            editor,
        );
    }

    let document = pane.document();
    let has_path = pane.path.is_some();
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let tab = document
        .map(|tab| ContentTab {
            path: &tab.path,
            editor: &tab.editor,
            scroll_id: tab.scroll_id.clone(),
            truncated: tab.truncated,
            message: pane.notice(app, &tab.path)
                .map(|message| message.render(i18n).expect("preview template")),
            markdown_preview: tab.editor.markdown_preview().map(|(source, document)| {
                markdown_content::render_preview(
                    source,
                    document,
                    i18n,
                    &app.effective_editor_theme(),
                    |url| Message::Preview(Box::new(PreviewMessage::DocumentLink(url))),
                    crate::app::message::preview::open_markdown_path,
                    (!tab.read_only && !tab.truncated).then_some(move |toggle| {
                        Message::Preview(Box::new(PreviewMessage::ToggleMarkdownTask(tab.scroll_id.clone(), toggle)))
                    }),
                )
                .into()
            }),
        });
    let empty: Element<'_, Message> = if pane.standalone || !app.file_manager.file_manager_show_changes || has_path {
        iced::widget::container(iced::widget::text(i18n.__("未选择文件"))).width(Length::Fill).height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center).align_y(iced::alignment::Vertical::Center).into()
    } else { crate::app::components::git_panel::view(app) };
    let editor_id = tab.as_ref().map(|tab| tab.scroll_id.clone());
    let project_path = app.navigation_tabs.project_path.clone().filter(|_| !pane.resource && !pane.standalone);
    content::build_content_base(tab, has_path, i18n, empty.map(ContentMessage::External),
        #[cfg(not(target_arch = "wasm32"))]
        if pane.focused {
            super::super::lsp_overlay::lsp_overlay(app).map(ContentMessage::External)
        } else {
            iced::widget::Space::new().into()
        },
    ).map(move |action| match action {
        ContentMessage::External(message) => message,
        ContentMessage::EditorEvent(iced_code_editor::Message::CanvasFocusLost) => {
            editor_id.as_ref().map_or(Message::None, |id| Message::PreviewEditorUnfocused {
                project_path: project_path.clone(),
                tab_id: Box::new(id.clone()),
            })
        }
        ContentMessage::EditorEvent(event) => Message::Preview(Box::new(PreviewMessage::EditorEvent(event))),
        #[cfg(not(target_arch = "wasm32"))]
        ContentMessage::MouseEntered => Message::Preview(Box::new(PreviewMessage::EditorMouseEntered)),
        #[cfg(not(target_arch = "wasm32"))]
        ContentMessage::MouseExited => Message::Preview(Box::new(PreviewMessage::EditorMouseExited)),
    })
}
