use desktop_chat_tools::state::KnowledgeSelection;
use desktop_i18n::I18n;
use desktop_session::message::chat::selection::KnowledgeMessage as Action;
use iced::widget::text_editor;

pub fn apply_edit(state: &mut KnowledgeSelection, action: Action) {
    match action {
        Action::Search(query) => state.query = query,
        Action::Toggle(id) => state.toggle(&id),
        Action::Clear => state.clear(),
        _ => {}
    }
}

fn selection_prompt(i18n: I18n, state: &KnowledgeSelection, ids: &[String]) -> String {
    let names = ids
        .iter()
        .map(|id| serde_json::Value::String(state.label(id).to_owned()).to_string())
        .collect::<Vec<_>>()
        .join(", ");
    i18n.sprintf("请按需使用本地知识库：%s。", &[names.into()])
}

pub fn confirm_draft(
    state: &mut KnowledgeSelection,
    editor: &mut text_editor::Content,
    i18n: I18n,
) -> bool {
    if !state.can_confirm() {
        return false;
    }
    let Some(snapshot) = state.validated_snapshot() else {
        return false;
    };
    let prompt = selection_prompt(i18n, state, &snapshot.ids);
    let previous = state.confirm_draft(snapshot, prompt.clone());
    let draft = editor.text();
    let mut lines: Vec<_> = draft.split_inclusive('\n').collect();
    if let Some(previous) = previous
        && let Some(index) = lines.iter().rposition(|line| {
            line.trim_end_matches(['\r', '\n']) == previous.as_str()
        })
    {
        let replacement = format!("{prompt}{}", &lines[index][previous.len()..]);
        lines[index] = &replacement;
        *editor = text_editor::Content::with_text(&lines.concat());
        editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
    } else {
        super::quick_actions::apply_draft(editor, &prompt, false);
    }
    true
}
