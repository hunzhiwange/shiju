use super::subtask_phase_choices;

#[test]
fn subtask_phase_choices_include_one_more_than_current_or_sibling_phase() {
    assert_eq!(subtask_phase_choices(None, 0).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(subtask_phase_choices(Some(4), 0).last(), Some(5));
    assert_eq!(subtask_phase_choices(Some(5), 0).last(), Some(6));
    assert_eq!(subtask_phase_choices(None, 5).last(), Some(6));
}
