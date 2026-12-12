use iced::Element;



#[allow(dead_code)]
pub fn with_git_diff_comment<'a, Message: 'a>(
    editor: Option<Element<'a, Message>>,
    mut root_content: Element<'a, Message>,
) -> Element<'a, Message> {
    if let Some(editor) = editor {
        use iced::Length;
        use iced::widget::{container, opaque, stack};

        let modal_layer: Element<'_, Message> = opaque(
            container(editor)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .align_y(iced::alignment::Vertical::Top)
                .padding(iced::Padding { top: 84.0, right: 24.0, bottom: 24.0, left: 24.0 }),
        );

        root_content = stack![root_content, modal_layer].into();
    }

    root_content
}

pub fn with_git_diff_overlays<'a, Message: 'a>(
    editor: Option<Element<'a, Message>>,
    discard: Option<Element<'a, Message>>,
    root_content: Element<'a, Message>,
) -> Element<'a, Message> {
    use iced::Length;
    use iced::widget::{Space, container, opaque, stack};

    let comment: Element<'a, Message> = editor
        .map(|editor| {
            opaque(
                container(editor)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .align_y(iced::alignment::Vertical::Top)
                    .padding(iced::Padding { top: 84.0, right: 24.0, bottom: 24.0, left: 24.0 }),
            )
        })
        .unwrap_or_else(|| container(Space::new()).into());

    let discard: Element<'a, Message> = discard
        .unwrap_or_else(|| container(Space::new()).into());

    let overlays: Element<'a, Message> =
        stack![comment, discard].width(Length::Fill).height(Length::Fill).into();

    stack![root_content, overlays].into()
}
