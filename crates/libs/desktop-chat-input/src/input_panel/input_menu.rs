use desktop_session::message::chat::input::context_menus::{self, InputContextMenuState};
use iced::widget::text_editor;
#[derive(Clone, Copy)]
pub enum Action {
    Copy,
    Cut,
    SelectAll,
}
pub enum Effect {
    None,
    Copy(String),
    Focus,
}
pub struct Outcome {
    pub effect: Effect,
    pub sync_editor: bool,
}
pub fn update(
    menu: &mut InputContextMenuState,
    editor: &mut text_editor::Content,
    action: Action,
) -> Outcome {
    menu.close();
    match action {
        Action::Copy => {
            let selected = context_menus::copy_input_selection(editor);
            Outcome {
                effect: if selected.is_empty() { Effect::None } else { Effect::Copy(selected) },
                sync_editor: false,
            }
        }
        Action::Cut => {
            let selected = context_menus::cut_input_selection(editor);
            let changed = !selected.is_empty();
            Outcome {
                effect: if changed { Effect::Copy(selected) } else { Effect::None },
                sync_editor: changed,
            }
        }
        Action::SelectAll => {
            context_menus::select_all_input(editor);
            Outcome { effect: Effect::Focus, sync_editor: true }
        }
    }
}

pub fn marked_selection(
    editor: &text_editor::Content,
    selector: &desktop_chat_tools::state::SessionToolSelectorState,
) -> String {
    use desktop_chat_tools::state::ManualContextItem;
    use desktop_session::session::agent::cursor_byte;
    let body = editor.text();
    let cursor = editor.cursor();
    let active = cursor_byte(&body, cursor.position);
    let anchor = cursor_byte(&body, cursor.selection.unwrap_or(cursor.position));
    let range = active.min(anchor)..active.max(anchor);
    let Some(text) = body.get(range.clone()) else { return String::new() };
    ManualContextItem::marked_text(
        text,
        selector.context_entries().iter().filter_map(|(item, at)| {
            if *at < range.start || *at > range.end {
                return None;
            }
            (selector.selected_tags().contains(item) || (range.start < *at && *at < range.end))
                .then(|| (item, *at - range.start))
        }),
    )
}
