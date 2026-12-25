use crate::app::message::PreviewMessage;
use crate::app::message::preview::tab as editor;
use crate::app::{App, Message, Screen};
use desktop_editor::components::preview_panel::view::{
    ContentMessage,
    content::{self, ContentTab},
    markdown_content,
};
use iced::widget::text_editor;
use iced::{Element, Length};

pub fn build_content_base(app: &App) -> Element<'_, Message> {
    let (tabs, active_path) = editor::documents(app);
    if app.navigation_tabs.screen == Screen::Preview && tabs.is_empty() {
        return text_editor(&app.preview_state.blank_editor)
            .height(Length::Fill)
            .size(app.preview_state.current_font_size)
            .on_action(|action| Message::Preview(PreviewMessage::BlankEditorAction(action)))
            .into();
    }

    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let tab = editor::active_document(app)
        .map(|tab| ContentTab {
            path: &tab.path,
            editor: &tab.editor,
            scroll_id: tab.scroll_id.clone(),
            truncated: tab.truncated,
            message: editor::notice(app, &tab.path)
                .map(|message| message.render(i18n).expect("preview template")),
            markdown_preview: tab.editor.markdown_preview().map(|(source, document)| {
                markdown_content::render_preview(
                    source,
                    document,
                    i18n,
                    &app.effective_editor_theme(),
                    |url| Message::Preview(PreviewMessage::DocumentLink(url)),
                    crate::app::message::preview::open_markdown_path,
                    (!tab.read_only && !tab.truncated).then_some(move |toggle| {
                        Message::Preview(PreviewMessage::ToggleMarkdownTask(tab.scroll_id.clone(), toggle))
                    }),
                )
                .into()
            }),
        });
    let empty: Element<'_, Message> = if matches!(app.navigation_tabs.screen, crate::app::Screen::Preview) || !app.file_manager.file_manager_show_changes || active_path.is_some() {
        iced::widget::container(iced::widget::text(i18n.__("未选择文件"))).width(Length::Fill).height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center).align_y(iced::alignment::Vertical::Center).into()
    } else { crate::app::components::git_panel::view(app) };
    let editor_id = tab.as_ref().map(|tab| tab.scroll_id.clone());
    let project_path = editor::current_project(app).map(str::to_owned);
    content::build_content_base(tab, active_path.is_some(), i18n, empty.map(ContentMessage::External),
        #[cfg(not(target_arch = "wasm32"))]
        super::super::lsp_overlay::lsp_overlay(app).map(ContentMessage::External),
    ).map(move |action| match action {
        ContentMessage::External(message) => message,
        ContentMessage::EditorEvent(iced_code_editor::Message::CanvasFocusLost) => {
            editor_id.as_ref().map_or(Message::None, |id| Message::PreviewEditorUnfocused {
                project_path: project_path.clone(),
                tab_id: id.clone(),
            })
        }
        ContentMessage::EditorEvent(event) => Message::Preview(PreviewMessage::EditorEvent(event)),
        #[cfg(not(target_arch = "wasm32"))]
        ContentMessage::MouseEntered => Message::Preview(PreviewMessage::EditorMouseEntered),
        #[cfg(not(target_arch = "wasm32"))]
        ContentMessage::MouseExited => Message::Preview(PreviewMessage::EditorMouseExited),
    })
}
