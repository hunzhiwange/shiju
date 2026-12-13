use iced::widget::{Space, container, opaque, stack};
use iced::{Element, Length};

fn comment_layer<'a, Message: 'a>(editor: Element<'a, Message>) -> Element<'a, Message> {
    opaque(container(editor).center(Length::Fill).padding(24))
}

#[allow(dead_code)]
pub fn with_git_diff_comment<'a, Message: 'a>(
    editor: Option<Element<'a, Message>>,
    root_content: Element<'a, Message>,
) -> Element<'a, Message> {
    if let Some(editor) = editor {
        stack![root_content, comment_layer(editor)].into()
    } else {
        root_content
    }
}

pub fn with_git_diff_overlays<'a, Message: 'a>(
    editor: Option<Element<'a, Message>>,
    discard: Option<Element<'a, Message>>,
    root_content: Element<'a, Message>,
) -> Element<'a, Message> {
    let comment: Element<'a, Message> =
        editor.map(comment_layer).unwrap_or_else(|| container(Space::new()).into());

    let discard: Element<'a, Message> = discard.unwrap_or_else(|| container(Space::new()).into());

    let overlays: Element<'a, Message> =
        stack![comment, discard].width(Length::Fill).height(Length::Fill).into();

    stack![root_content, overlays].into()
}
