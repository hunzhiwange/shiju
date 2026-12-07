#[test]
fn reset_create_draft_rebuilds_state_and_synchronizes_prompt_editor() {
    let mut draft = desktop_task_model::TaskDraft::default();
    draft.prompt = "stale draft".to_string();
    let mut prompt_editor = iced::widget::text_editor::Content::with_text("stale editor");

    crate::draft::reset_create_draft(&mut draft, &mut prompt_editor);

    assert!(draft.prompt.is_empty());
    assert!(prompt_editor.text().is_empty());
}
