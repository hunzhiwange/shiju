use super::{App, Message, message};
use iced::Element;

pub(crate) fn with_create_project_modal<'a>(
    app: &'a App,
    root: Element<'a, Message>,
) -> Element<'a, Message> {
    desktop_workspace::views::modals::create_project::with_create_project_modal(
        app.navigation_sidebar.create_project_modal.as_ref(),
        app.general_settings.desktop_locale,
        |event| {
            use desktop_workspace::views::modals::create_project::Event;
            Message::View(Box::new(match event {
                Event::NameChanged(value) => message::ViewMessage::CreateProjectNameChanged(value),
                Event::ParentDirectoryChanged(value) => {
                    message::ViewMessage::CreateProjectParentChanged(value)
                }
                Event::BrowseParentDirectory => message::ViewMessage::CreateProjectBrowseParent,
                Event::InitGitToggled(checked) => {
                    message::ViewMessage::CreateProjectInitGitToggled(checked)
                }
                Event::OpenExistingFolder => message::ViewMessage::CreateProjectOpenExistingFolder,
                Event::Submit => message::ViewMessage::CreateProjectSubmitted,
                Event::Cancel => message::ViewMessage::CreateProjectCancelled,
            }))
        },
        root,
    )
}
