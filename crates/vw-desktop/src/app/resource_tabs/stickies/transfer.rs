use super::{Action, Message, Task, send};
use rfd::AsyncFileDialog;

pub(super) fn export(text: String) -> Task<Message> {
    Task::perform(
        async move {
            let Some(file) = AsyncFileDialog::new()
                .add_filter("Markdown", &["md"])
                .set_file_name("note.md")
                .save_file()
                .await
            else {
                return Message::None;
            };
            if file.write(text.as_bytes()).await.is_err() {
                send(Action::ExportFailed)
            } else {
                Message::None
            }
        },
        std::convert::identity,
    )
}
