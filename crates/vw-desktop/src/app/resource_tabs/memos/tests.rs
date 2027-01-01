use super::table::Filter;
use super::*;
use crate::app::resource_tabs as tabs;

fn ready() -> State {
    let mut state = State { status: Status::Ready, ..Default::default() };
    state.insert_blank(true);
    state
}

#[test]
fn sheet_and_text_edits_survive_switching_and_delete_requires_confirmation() {
    let mut state = ready();
    let key = Sheet::MAX_COLUMNS + 2;
    for action in [
        Action::SelectCell(key),
        Action::CellValue("周四".into()),
        Action::Bold,
        Action::Fill(Fill::Green),
        Action::Align(Align::Right),
        Action::Create(false),
        Action::Edit(text_editor::Action::Edit(text_editor::Edit::Insert('记'))),
        Action::Select(1),
    ] {
        let _ = state.edit(action);
    }
    assert!(matches!(&state.book.notes[0].body, Body::Text(body) if body == "记"));
    let Body::Sheet(sheet) = &state.book.notes[1].body else { panic!() };
    assert!(sheet.valid());
    let cell = &sheet.cells[&key];
    assert_eq!(cell.value, "周四");
    assert!(cell.bold && cell.fill == Fill::Green && cell.align == Align::Right);
    let _ = state.edit(Action::Ask(Some(Confirm::Delete)));
    let _ = state.edit(Action::Ask(None));
    let _ = state.edit(Action::Confirm);
    assert_eq!(state.book.notes.len(), 2);
    let _ = state.edit(Action::Ask(Some(Confirm::Delete)));
    let _ = state.edit(Action::Confirm);
    assert_eq!(state.list_indices(), [0]);
    assert_eq!(state.main.editor.text(), "记");
    assert!(matches!(state.edits.last(), Some(Edit::Place(1, p)) if p.trashed));
    let _ = state.edit(Action::BrowseTrash);
    assert_eq!(state.list_indices(), [1]);
    let _ = state.edit(Action::CellValue("changed".into()));
    let _ = state.edit(Action::Title("changed".into()));
    let _ = state.edit(Action::Restore(1));
    assert!(state.list_indices().is_empty());
    let _ = state.edit(Action::BrowseMain);
    assert_eq!(state.list_indices(), [0, 1]);
    let Body::Sheet(sheet) = &state.book.notes[1].body else { panic!() };
    assert_eq!(sheet.cells.len(), 1);
    assert_eq!(sheet.cells[&key].value, "周四");
    assert!(state.book.notes[1].title.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn launcher_restores_only_a_target_and_ignores_responses_from_previous_gateway() {
    let mut app = App::new().0;
    let _ = tabs::update(&mut app, Event::NewMain);
    let id = tabs::active_promoted(&app).unwrap();
    let _ = tabs::update(&mut app, Event::OpenMemos(id));
    let generation = app.resource_tabs.memos.generation;
    let _ = update(&mut app, Action::Loaded(generation, Some(Notebook::default())));
    let _ = update(&mut app, Action::Title("工作".into()));
    assert_eq!(
        serde_json::json!(tabs::promoted_target(&app, id)),
        serde_json::json!({"kind":"memos"})
    );
    assert!(app.resource_tabs.memos.status == Status::Pending);
    tabs::clear_for_gateway_change(&mut app);
    let _ = update(&mut app, Action::Loaded(generation, Some(Notebook::default())));
    assert!(app.resource_tabs.memos.book.notes.is_empty());
    assert!(app.resource_tabs.memos.status == Status::Idle);
}

#[test]
fn stale_save_completion_cannot_replace_newer_edits() {
    let mut app = App::new().0;
    app.resource_tabs.memos = ready();
    let state = &mut app.resource_tabs.memos;
    state.generation = 3;
    state.status = Status::Saving(3);
    let _ = state.edit(Action::Title("计划".into()));
    let _ = update(&mut app, Action::Saved(2, Ok(true)));
    assert!(app.resource_tabs.memos.status == Status::Saving(3));
    assert_eq!(app.resource_tabs.memos.book.revision, 0);
    assert_eq!(app.resource_tabs.memos.book.notes[0].title, "计划");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn markdown_import_creates_a_text_memo_after_other_edits() {
    let mut app = App::new().0;
    let mut state = ready();
    state.importing = Some(state.generation);
    let request = state.generation;
    let _ = state.edit(Action::Title("原备忘录".into()));
    let _ = state.edit(Action::BrowseArchive);
    let _ = state.edit(Action::Search("旧搜索".into()));
    app.resource_tabs.memos = state;

    let source = "# 计划\n\n- [ ] 准备材料\n";
    let _ = update(&mut app, Action::Imported(request, None, Ok(Some(source.into()))));
    let state = &app.resource_tabs.memos;
    assert_eq!(state.book.notes.len(), 2);
    assert_eq!(state.book.notes[1].title, "原备忘录");
    assert!(!state.main.archive && state.main.query.is_empty() && state.main.preview);
    let Some(Edit::Create(note)) = state.edits.last() else { panic!() };
    assert!(note.valid() && matches!(&note.body, Body::Text(body) if body == source));
    assert!(state.importing.is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn late_markdown_import_does_not_replace_the_focused_editor() {
    let mut app = App::new().0;
    let mut state = ready();
    state.tabs.mount(&mut state.main, 1);
    let _ = state.edit(Action::Title("existing".into()));
    let request = state.generation;
    state.importing = Some(request);
    state.tabs.mount(&mut state.main, 2);
    let _ = state.select(0);
    let _ = state.edit(Action::Search("existing".into()));
    app.resource_tabs.memos = state;
    let _ = update(&mut app, Action::Imported(request, Some(1), Ok(Some("imported".into()))));
    let state = &app.resource_tabs.memos;
    assert_eq!(state.main.query, "existing");
    assert_eq!(state.book.notes[state.main.selected].title, "existing");
    assert_eq!(state.tabs.parked[&1].editor.text(), "imported");
}

#[test]
fn multi_column_filters_use_display_values_and_preserve_row_addresses() {
    let mut state = ready();
    for (key, value) in [(4, "Status"), (30, "Booked"), (56, "Idea"), (82, "=E2"), (78, "Lisbon")] {
        let _ = state.edit(Action::SelectCell(key));
        let _ = state.edit(Action::FormulaValue(value.into()));
    }
    state.main.table.pending = false;
    state.main.table.results.insert(82, "Booked".into());
    for action in [
        Action::ShowFilter(Some(4)),
        Action::ToggleValue("Booked".into()),
        Action::ApplyFilter,
        Action::ShowFilter(None),
        Action::FilterQuery("lis".into()),
        Action::ApplyFilter,
    ] {
        let _ = state.edit(action);
    }
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    let rows: Vec<_> = (0..sheet.rows).filter(|&r| state.main.table.visible(sheet, r)).collect();
    assert_eq!(rows, [0, 3]);
    assert_eq!(raw(sheet, 82), "=E2");
    let _ = state.edit(Action::CellValue("Porto".into()));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert!(state.main.table.visible(sheet, 3));
    let _ = state.edit(Action::SelectCell(0));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert!(!state.main.table.visible(sheet, 3));
}

#[test]
fn saved_table_filters_round_trip_and_can_be_loaded_and_edited() {
    let mut state = ready();
    for (key, value) in [
        (0, "Task"),
        (1, "Status"),
        (26, "Alpha"),
        (27, "Done"),
        (52, "Alpha"),
        (53, "Open"),
        (78, "Beta"),
        (79, "Done"),
    ] {
        let _ = state.edit(Action::SelectCell(key));
        let _ = state.edit(Action::CellValue(value.into()));
    }
    for action in [
        Action::ShowFilter(None),
        Action::FilterRuleColumn(Some(0)),
        Action::FilterQuery("Alpha".into()),
        Action::AddFilterRule,
        Action::FilterRuleColumn(Some(1)),
        Action::FilterQuery("Done".into()),
        Action::FilterPresetName("Done tasks".into()),
        Action::SaveFilterPreset,
        Action::ClearFilters,
    ] {
        let _ = state.edit(action);
    }
    let wire = serde_json::to_vec(&state.book).unwrap();
    state.book = serde_json::from_slice(&wire).unwrap();
    assert!(state.book.valid());
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert!(sheet.filter_rules.is_empty());
    assert_eq!(sheet.filter_presets[0].rules.len(), 2);

    for action in [
        Action::ShowFilter(None),
        Action::SelectFilterPreset(Some(0)),
        Action::ApplyFilter,
    ] {
        let _ = state.edit(action);
    }
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(&state.main.table.rows(sheet), &[0, 1]);
    for action in [
        Action::ShowFilter(None),
        Action::SelectFilterPreset(Some(0)),
        Action::SelectFilterRule(1),
        Action::FilterQuery("Open".into()),
        Action::SaveFilterPreset,
    ] {
        let _ = state.edit(action);
    }
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(&state.main.table.rows(sheet), &[0, 2]);
    assert_eq!(sheet.filter_presets.len(), 1);
    assert_eq!(sheet.filter_presets[0].rules[1].filter.query, "Open");
}

#[test]
fn blank_filter_groups_empty_and_whitespace_display_values() {
    let mut state = ready();
    for (key, value) in
        [(1, "Status"), (2, "　"), (27, " \t"), (52, "Task"), (79, "Done"), (106, "　")]
    {
        let _ = state.edit(Action::SelectCell(key));
        let _ = state.edit(Action::FormulaValue(value.into()));
    }
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(state.main.table.filter_columns(sheet).collect::<Vec<_>>(), [1]);

    for (actions, expected) in [
        (
            &[Action::ShowFilter(Some(1)), Action::ToggleValue(String::new())][..],
            [true, true, false],
        ),
        (
            &[
                Action::ClearFilters,
                Action::ShowFilter(None),
                Action::SetFilterCondition(FilterCondition::Empty),
            ][..],
            [true, false, false],
        ),
        (&[Action::ClearFilters, Action::ShowFilter(None)][..], [true, true, true]),
    ] {
        for action in actions.iter().cloned().chain(std::iter::once(Action::ApplyFilter)) {
            let _ = state.edit(action);
        }
        let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
        assert!(state.main.table.visible(sheet, 0));
        assert_eq!([1, 2, 3].map(|row| state.main.table.visible(sheet, row)), expected);
    }
}

#[test]
fn filter_conditions_apply_to_display_values_in_one_or_all_columns() {
    let mut state = ready();
    for (key, value) in [
        (0, "Status"),
        (26, "Alpha"),
        (52, "Alphabet"),
        (53, "Alpha"),
        (78, "Beta"),
        (104, "　"),
        (105, "Other"),
    ] {
        let _ = state.edit(Action::SelectCell(key));
        let _ = state.edit(Action::FormulaValue(value.into()));
    }

    for (condition, expected_column, expected_all) in [
        (FilterCondition::Contains, [0, 1, 2].as_slice(), [0, 1, 2].as_slice()),
        (FilterCondition::NotContains, &[0, 3, 4, 5], &[0, 3, 4, 5]),
        (FilterCondition::Equals, &[0, 1], &[0, 1, 2]),
        (FilterCondition::NotEquals, &[0, 2, 3, 4, 5], &[0, 3, 4, 5]),
        (FilterCondition::Empty, &[0, 4, 5], &[0, 5]),
        (FilterCondition::NotEmpty, &[0, 1, 2, 3], &[0, 1, 2, 3, 4]),
    ] {
        for (column, expected) in [(Some(0), expected_column), (None, expected_all)] {
            for action in [
                Action::ClearFilters,
                Action::ShowFilter(column),
                Action::SetFilterCondition(condition),
                Action::FilterQuery(" ALPHA ".into()),
                Action::ApplyFilter,
            ] {
                let _ = state.edit(action);
            }
            let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
            let visible: Vec<_> =
                (0..=5).filter(|&row| state.main.table.visible(sheet, row)).collect();
            assert_eq!(visible, expected);
        }
    }
}

#[test]
fn custom_color_only_changes_selected_cell() {
    let mut state = ready();
    for (key, value) in
        [(4, "Booked"), (30, "Booked"), (56, "Idea"), (81, "Booked"), (82, "Booked")]
    {
        let _ = state.edit(Action::SelectCell(key));
        let _ = state.edit(Action::CellValue(value.into()));
    }
    let color = Fill::Custom([225, 244, 225]);
    let _ = state.edit(Action::ShowColor("#E1F4E1".into()));
    let _ = state.edit(Action::ColorHex("#E1F4E1".into()));
    let saved = serde_json::to_string(&state.book).unwrap();
    let book: Notebook = serde_json::from_str(&saved).unwrap();
    let Body::Sheet(sheet) = &book.notes[0].body else { panic!() };
    for (&key, cell) in &sheet.cells {
        assert!(cell.fill == if key == 82 { color } else { Fill::None });
    }
    let _ = state.edit(Action::Fill(Fill::None));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert!(sheet.cells[&30].fill == Fill::None && sheet.cells[&82].fill == Fill::None);
}

#[test]
fn split_sheets_keep_selections_and_receive_their_own_late_results() {
    let mut app = App::new().0;
    app.resource_tabs.memos = ready();
    let state = &mut app.resource_tabs.memos;
    state.tabs.mount(&mut state.main, 1);
    let _ = state.edit(Action::FormulaValue("=1+1".into()));
    let _ = state.edit(Action::Search("first".into()));
    let revision = state.main.table.revision;
    assert!(state.tabs.mount(&mut state.main, 2));
    let _ = state.edit(Action::Create(true));
    let _ = state.edit(Action::FormulaValue("=2+2".into()));
    let _ = update(&mut app, Action::Calculated(revision, Some(CellValues::from([(0, "2".into())]))));
    let state = &mut app.resource_tabs.memos;
    assert!(state.main.table.pending);
    assert!(state.main.query.is_empty());
    assert_eq!(state.main.selected, 0);
    assert!(!state.tabs.mount(&mut state.main, 1));
    assert_eq!(state.main.table.results[&0], "2");
    assert_eq!(state.main.query, "first");
    assert_eq!(state.main.selected, 1);
}

#[test]
fn switching_notes_discards_late_formula_results() {
    let mut app = App::new().0;
    app.resource_tabs.memos = ready();
    let state = &mut app.resource_tabs.memos;
    let _ = state.edit(Action::FormulaValue("=1+1".into()));
    let old = state.main.table.revision;
    let _ = state.edit(Action::Create(true));
    let _ = state.edit(Action::FormulaValue("=2+2".into()));
    let current = state.main.table.revision;
    let _ = update(&mut app, Action::Calculated(old, Some(CellValues::from([(0, "2".into())]))));
    assert!(app.resource_tabs.memos.main.table.pending);
    let _ =
        update(&mut app, Action::Calculated(current, Some(CellValues::from([(0, "4".into())]))));
    assert_eq!(app.resource_tabs.memos.main.table.results[&0], "4");
}

#[test]
fn reverse_drag_counts_visible_numbers_and_formula_results_without_editing_the_note() {
    let mut state = ready();
    let b = |row: u16| (row - 1) * Sheet::MAX_COLUMNS + 1;
    let Body::Sheet(sheet) = &mut state.book.notes[0].body else { panic!() };
    sheet.cells.entry(b(3)).or_default().value = "234".into();
    sheet.cells.entry(b(5)).or_default().value = "=B3".into();
    state.main.table.results.insert(b(5), "234".into());
    let _ = state.edit(Action::SelectRange(b(5), b(2)));
    assert!(state.status == Status::Ready);
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    let range = state.main.table.selection(state.main.cell);
    let stats = state.main.table.stats(sheet, range.keys(0..sheet.rows));
    assert_eq!(stats.count, 2);
    assert_eq!(stats.sum, 468.0);
    assert_eq!(stats.average(), Some(234.0));
    let _ = state.edit(Action::SelectCell(b(4)));
    assert_eq!(state.main.table.range_end, None);
    assert_eq!(state.main.cell, b(4));
}

#[test]
fn column_statistics_and_formatting_skip_filtered_rows() {
    let mut state = ready();
    let Body::Sheet(sheet) = &mut state.book.notes[0].body else { panic!() };
    for (key, value) in
        [(1, "Price"), (26, "yes"), (27, "$1,234.25"), (53, "999"), (78, "yes"), (79, "'100")]
    {
        sheet.cells.entry(key).or_default().value = value.into();
    }
    let last = (sheet.rows - 1) * Sheet::MAX_COLUMNS + 1;
    for action in [
        Action::ShowFilter(Some(0)),
        Action::ToggleValue("yes".into()),
        Action::ApplyFilter,
        Action::SelectRange(1, last),
        Action::Bold,
        Action::Fill(Fill::Blue),
    ] {
        let _ = state.edit(action);
    }
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    let visible = (0..sheet.rows).filter(|&row| state.main.table.visible(sheet, row));
    let stats =
        state.main.table.stats(sheet, state.main.table.selection(state.main.cell).keys(visible));
    assert_eq!(stats.count, 3);
    assert_eq!(stats.sum, 1234.25);
    assert_eq!(stats.average(), Some(1234.25));
    for (&key, cell) in &sheet.cells {
        let marked = matches!(key, 1 | 27 | 79);
        assert_eq!(cell.bold, marked);
        assert_eq!(cell.fill == Fill::Blue, marked);
    }
    let _ = state.edit(Action::ClearFilters);
    assert_eq!(state.main.table.range_end, None);
}

#[test]
fn rectangular_selection_normalizes_each_axis_and_excludes_outside_cells() {
    let mut state = ready();
    let _ = state.edit(Action::SelectRange(28, 53)); // C2 to B3
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    let range = state.main.table.selection(state.main.cell);
    assert_eq!(range.keys(0..sheet.rows).collect::<Vec<_>>(), [27, 28, 53, 54]);
    let stats = state.main.table.stats(sheet, range.keys(0..sheet.rows));
    assert_eq!(stats.count, 0);
    assert_eq!(stats.average(), None);
    let _ = state.edit(Action::FormulaValue("42".into()));
    assert_eq!(state.main.table.range_end, None);
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(sheet.cells.len(), 1);
    assert_eq!(raw(sheet, 28), "42");
}

#[test]
fn blank_draft_does_not_shift_gateway_delete_index() {
    let mut state = ready();
    let _ = state.edit(Action::Title("计划".into()));
    let _ = state.edit(Action::Create(false));
    let _ = state.edit(Action::Select(1));
    let _ = state.edit(Action::Ask(Some(Confirm::Delete)));
    let _ = state.edit(Action::Confirm);
    let _ = state.edit(Action::BrowseTrash);
    let _ = state.edit(Action::DeleteRow(1));
    let _ = state.edit(Action::Confirm);
    assert!(
        matches!(state.edits.as_slice(), [Edit::Create(_), Edit::Place(0, p), Edit::Delete(0)] if p.trashed)
    );
    let _ = state.edit(Action::BrowseMain);
    assert_eq!(state.book.notes.len(), 1);
    assert_eq!(state.book.notes[0].modified, 0);
    let _ = state.edit(Action::Ask(Some(Confirm::Delete)));
    let _ = state.edit(Action::Confirm);
    assert_eq!(state.edits.len(), 3);
}

#[test]
fn text_color_is_independent_of_fill_and_old_cells_default_to_auto() {
    let mut state = ready();
    let color = [192, 32, 45];
    for action in [
        Action::SelectRange(28, 27),
        Action::Fill(Fill::Yellow),
        Action::ShowTextColor("#C0202D".into()),
        Action::TextColor(Some(color)),
    ] {
        let _ = state.edit(action);
    }
    let stored = serde_json::to_string(&state.book).unwrap();
    let loaded: Notebook = serde_json::from_str(&stored).unwrap();
    let Body::Sheet(sheet) = &loaded.notes[0].body else { panic!() };
    for key in [27, 28] {
        assert_eq!(sheet.cells[&key].text_color, Some(color));
        assert!(sheet.cells[&key].fill == Fill::Yellow);
    }
    let _ = state.edit(Action::TextColor(None));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert!(sheet.cells.values().all(|c| c.text_color.is_none() && c.fill == Fill::Yellow));
    let legacy = serde_json::to_string(&sheet.cells[&27]).unwrap();
    assert!(!legacy.contains("text_color"));
    assert_eq!(serde_json::from_str::<Cell>(&legacy).unwrap().text_color, None);
}

#[test]
fn excel_clipboard_round_trip_expands_sheet_and_preserves_empty_and_quoted_fields() {
    let mut state = ready();
    let Body::Sheet(sheet) = &mut state.book.notes[0].body else { panic!() };
    let start = 24 * Sheet::MAX_COLUMNS + 6;
    state.main.cell = start;
    sheet.cells.entry(start + 1).or_default().value = "old".into();
    sheet.cells.entry(start + 1).or_default().text_color = Some([12, 34, 56]);
    let input = "项目\t\t金额\r\n\"周一\t会议\"\t\"两行\n带\"\"引号\"\"\"\t234\r\n\t\t\r\n";
    state.main.table.paste_cells(sheet, &mut state.main.cell, input).unwrap();
    assert!(sheet.valid());
    assert_eq!((sheet.rows, sheet.columns), (27, 9));
    assert_eq!(raw(sheet, start + 1), "");
    assert_eq!(sheet.cells[&(start + 1)].text_color, Some([12, 34, 56]));
    assert_eq!(raw(sheet, start + Sheet::MAX_COLUMNS + 1), "两行\n带\"引号\"");
    assert_eq!(state.main.table.copy_cells(sheet, state.main.cell), input);
    let end = state.main.table.range_end.unwrap();
    state.main.table.range_end = Some(start);
    assert_eq!(state.main.table.copy_cells(sheet, end), input);
}

#[test]
fn clipboard_uses_visible_rows_and_rejects_overflow_before_writing() {
    let mut state = ready();
    let Body::Sheet(sheet) = &mut state.book.notes[0].body else { panic!() };
    for (key, value) in [(26, "yes"), (27, "=2+2"), (53, "hidden"), (78, "yes"), (79, "9")] {
        sheet.cells.entry(key).or_default().value = value.into();
    }
    state.main.table.results.insert(27, "4".into());
    state.main.table.filters.entry(Some(0)).or_default().query = "yes".into();
    state.main.cell = 79;
    state.main.table.range_end = Some(27);
    assert_eq!(state.main.table.copy_cells(sheet, state.main.cell), "4\r\n9\r\n");
    let before = sheet.clone();
    assert!(state.main.table.paste_cells(sheet, &mut state.main.cell, "1\n2\n3").is_err());
    assert!(*sheet == before);
    state.main.table.paste_cells(sheet, &mut state.main.cell, "1\n2").unwrap();
    assert_eq!((raw(sheet, 27), raw(sheet, 53), raw(sheet, 79)), ("1", "hidden", "2"));
    assert!(!state.main.table.results.contains_key(&27));
    state.main.table.paste_cells(sheet, &mut state.main.cell, "same").unwrap();
    assert_eq!((raw(sheet, 27), raw(sheet, 53), raw(sheet, 79)), ("same", "hidden", "same"));
    let before = sheet.clone();
    assert!(state.main.table.paste_cells(sheet, &mut state.main.cell, &"x\t".repeat(25)).is_err());
    assert!(*sheet == before);
}

fn paste_body(source: &str) -> Action {
    Action::Edit(text_editor::Action::Edit(text_editor::Edit::Paste(source.to_owned().into())))
}

#[test]
fn markdown_tasks_follow_memo_reordering_and_save_the_updated_markers() {
    let mut state = ready();
    let source = "# 采购\n\n- [ ] 早餐\n  - [ ] **牛奶**\n  - [x] 面包\n\n```\n- [ ] 示例\n```";
    for action in [
        Action::Create(false),
        paste_body(source),
        Action::Create(false),
        paste_body("另一条"),
        Action::Select(1),
    ] {
        let _ = state.edit(action);
    }
    assert!(state.main.preview);
    assert_eq!(state.document(1).unwrap().progress(), (1, 3));
    assert_eq!(state.document(0).unwrap().first_line().as_deref(), Some("另一条"));
    let _ = state.edit(Action::ToggleTask(1, 1));
    assert_eq!(state.main.selected, 0);
    assert!(state.main.preview);
    assert_eq!(state.document(0).unwrap().progress(), (3, 3));
    assert_eq!(state.document(1).unwrap().first_line().as_deref(), Some("另一条"));
    let expected = source.replace("[ ] 早餐", "[x] 早餐").replace("[ ] **牛奶**", "[x] **牛奶**");
    assert_eq!(state.main.editor.text(), expected);
    assert!(matches!(
        state.edits.last(),
        Some(Edit::Update(1, Note { body: Body::Text(body), .. })) if body == &expected
    ));
    let generation = state.generation;
    let _ = state.edit(Action::ToggleTask(1, 0));
    let _ = state.edit(Action::ToggleTask(0, 3));
    assert_eq!(state.generation, generation);
    let _ = state.edit(Action::ToggleTask(0, 0));
    assert_eq!(state.document(0).unwrap().progress(), (0, 3));
    let _ = state.edit(Action::Preview);
    assert!(!state.main.preview);
    assert!(state.main.editor.text().contains("- [ ] 面包"));
    assert!(state.main.editor.text().ends_with("```\n- [ ] 示例\n```"));
}

#[test]
fn memo_history_restores_formatting_and_resets_for_a_new_note() {
    use markdown::{Command, Format};
    let mut state = ready();
    let _ = state.edit(Action::Create(false));
    let _ = state.edit(paste_body("选区"));
    let _ = state.edit(Action::Edit(text_editor::Action::SelectAll));
    let _ = state.edit(Action::Format(Command::Apply(Format::InlineCode)));
    let _ = state.edit(Action::Format(Command::Undo));
    assert_eq!(state.main.editor.text(), "选区");
    let _ = state.edit(Action::Format(Command::Redo));
    assert_eq!(state.main.editor.text(), "`选区`");
    let _ = state.edit(Action::Create(false));
    let _ = state.edit(Action::Format(Command::Undo));
    assert!(state.main.editor.text().is_empty());
}

#[test]
fn selection_bar_requires_selected_text_and_keeps_selection_for_formatting() {
    use markdown::{Command, Format, Menu};
    let mut state = ready();
    let anchor = Some(iced::Point::new(120.0, 80.0));
    let _ = state.edit(Action::Create(false));
    let _ = state.edit(paste_body("选区"));
    let _ = state.edit(Action::Format(Command::SelectionBar(anchor)));
    assert!(state.main.toolbar.selection_anchor.is_none());

    let generation = state.generation;
    let _ = state.edit(Action::Edit(text_editor::Action::SelectAll));
    let _ = state.edit(Action::Format(Command::SelectionBar(anchor)));
    let click = iced::Point::new(180.0, 120.0);
    let _ = state.edit(Action::Format(Command::Menu(Menu::Context(click))));
    assert_eq!(state.main.toolbar.selection_anchor, Some(click));
    assert!(matches!(state.main.toolbar.menu, Menu::SelectionContext));
    let _ = state.edit(Action::Format(Command::Menu(Menu::More)));
    assert_eq!(state.main.toolbar.selection_anchor, Some(click));
    assert_eq!(state.generation, generation);
    let _ = state.edit(Action::Format(Command::Apply(Format::InlineCode)));
    assert_eq!(state.main.editor.text(), "`选区`");
    assert!(state.main.toolbar.selection_anchor.is_none());
}

#[test]
fn memo_markdown_formatting_updates_preview_but_opening_menus_does_not_save() {
    use markdown::{Command, Format, Menu};
    let mut state = ready();
    let _ = state.edit(Action::Create(false));
    let _ = state.edit(Action::Format(Command::Menu(Menu::Color)));
    let _ = state.edit(Action::Format(Command::Color("#1464A6".into())));
    assert!(state.edits.is_empty());
    let _ = state.edit(Action::Format(Command::Menu(Menu::Closed)));
    for action in [
        paste_body("颜色"),
        Action::Edit(text_editor::Action::SelectAll),
        Action::Format(Command::Apply(Format::TextColor([20, 100, 166]))),
        Action::Format(Command::Apply(Format::Underline)),
        Action::Preview,
    ] {
        let _ = state.edit(action);
    }
    let doc = state.document(0).unwrap();
    assert_eq!(doc.first_line().as_deref(), Some("颜色"));
    assert!(doc.lines[0].spans[0].underline);
    assert_eq!(doc.lines[0].spans[0].color, Some(iced::Color::from_rgb8(20, 100, 166)));
    let generation = state.generation;
    let _ = state.edit(Action::Format(Command::Apply(Format::Bold)));
    assert_eq!(state.generation, generation);
}

#[test]
fn memo_checklists_continue_until_empty_and_sheet_ignores_markdown_actions() {
    use markdown::{Command, Format};
    let mut state = ready();
    let _ = state.edit(Action::Preview);
    let _ = state.edit(Action::ToggleTask(0, 0));
    let _ = state.edit(Action::Format(Command::Apply(Format::TaskList)));
    assert!(state.edits.is_empty());
    assert!(!state.main.preview);
    let enter = || Action::Edit(text_editor::Action::Edit(text_editor::Edit::Enter));
    for action in [
        Action::Create(false),
        Action::Format(Command::Apply(Format::TaskList)),
        paste_body("买茶"),
        enter(),
    ] {
        let _ = state.edit(action);
    }
    assert_eq!(state.main.editor.text(), "- [ ] 买茶\n- [ ] ");
    let _ = state.edit(enter());
    assert_eq!(state.main.editor.text(), "- [ ] 买茶\n");
    assert_eq!(state.document(0).unwrap().progress(), (0, 1));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn floating_memo_follows_reordering_and_does_not_depend_on_the_active_tab() {
    let mut app = App::new().0;
    app.resource_tabs.memos = ready();
    let state = &mut app.resource_tabs.memos;
    for action in [Action::Create(false), paste_body("- [ ] 买茶"), Action::Desktop] {
        let _ = state.edit(action);
    }
    let first = state.window_id(0).unwrap();
    for action in [Action::Create(false), paste_body("周末"), Action::Desktop] {
        let _ = state.edit(action);
    }
    let second = state.window_id(0).unwrap();
    assert_eq!(state.window_id(1), Some(first));
    let _ = tabs::update(&mut app, Event::MemoWindow(first, Action::ToggleTask(1, 0)));
    let state = &mut app.resource_tabs.memos;
    assert_eq!(state.window_id(0), Some(first));
    assert_eq!(state.window_id(1), Some(second));
    assert_eq!(state.main.selected, 1);
    assert_eq!(state.main.editor.text(), "周末");
    assert_eq!(state.windows[&first].editor.text(), "- [x] 买茶");
    assert_eq!(state.document(0).unwrap().progress(), (1, 1));
    let _ = state.edit(Action::Select(0));
    let _ = state.edit_at(Some(first), Action::ToggleTask(0, 0));
    assert_eq!(state.main.editor.text(), "- [ ] 买茶");
    let _ = state.edit(Action::ToggleTask(0, 0));
    assert_eq!(state.windows[&first].editor.text(), "- [x] 买茶");
    let _ = state.edit(Action::Ask(Some(Confirm::Delete)));
    let _ = state.edit(Action::Confirm);
    assert!(state.closing.contains_key(&first));
    assert_eq!(state.window_id(1), Some(second));
    assert!(state.book.notes[0].placement.trashed);
    let _ = state.edit_at(Some(first), Action::Title("已关闭".into()));
    assert!(state.book.notes[0].title.is_empty());
    state.reset();
    assert!(state.windows.is_empty());
    assert!(state.closing.contains_key(&second));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn pin_and_fold_are_local_to_the_memo_window_and_keep_the_draft() {
    let mut state = ready();
    let _ = state.edit(Action::Create(false));
    let _ = state.edit(Action::Desktop);
    let id = state.window_id(0).unwrap();
    let _ = state.edit(Action::Create(true));
    assert_eq!(state.window_id(1), Some(id));
    let size = Size::new(530.0, 420.0);
    let _ = state.edit_at(Some(id), Action::Pin);
    let _ = state.edit_at(Some(id), Action::Fold(Some(size)));
    let _ = state.edit_at(Some(id), Action::Fold(Some(Size::new(530.0, 36.0))));
    assert_eq!(state.windows[&id].expanded_size, Some(size));
    assert!(state.windows[&id].pinned);
    assert!(!state.windows[&id].preview);
    assert!(state.edits.is_empty());
    let _ = state.edit_at(Some(id), Action::Fold(None));
    assert_eq!(state.windows[&id].expanded_size, None);
    let _ = state.edit_at(Some(id), paste_body("草稿"));
    assert_eq!(state.window_id(0), Some(id));
    assert_eq!(state.main.selected, 1);
    assert!(
        matches!(state.edits.as_slice(), [Edit::Create(note)] if matches!(&note.body, Body::Text(s) if s == "草稿"))
    );
    let _ = state.edit(Action::Select(0));
    let _ = state.edit(Action::Desktop);
    assert!(state.windows.is_empty());
    assert!(state.closing.contains_key(&id));
    assert_eq!(state.main.editor.text(), "草稿");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn sampled_color_returns_to_the_originating_memo_window() {
    use crate::app::message::ViewMessage;

    let id = window::Id::unique();
    let sample = crate::app::components::color_picker::sample_action(|hex| {
        send(Action::ColorHex(hex))
    });
    let Message::SampleScreenColor(action) = windows::route(id, sample) else {
        panic!("expected screen sampler");
    };
    let Message::View(view) = action.apply("#12abef".into()) else {
        panic!("expected memo event");
    };
    assert!(matches!(
        *view,
        ViewMessage::ResourceTab(Event::MemoWindow(target, Action::ColorHex(hex)))
            if target == id && hex == "#12ABEF"
    ));
}

#[test]
fn floating_sheet_keeps_its_own_cell_and_formula_results() {
    let mut app = App::new().0;
    app.resource_tabs.memos = ready();
    let state = &mut app.resource_tabs.memos;
    let _ = state.edit(Action::Desktop);
    let id = state.window_id(0).unwrap();
    let _ = state.edit_at(Some(id), Action::SelectCell(1));
    let _ = state.edit_at(Some(id), Action::FormulaValue("=2+3".into()));
    assert_eq!(state.main.cell, 0);
    assert_eq!(state.windows[&id].cell, 1);
    assert_ne!(state.main.id(FORMULA), state.windows[&id].id(FORMULA));
    let revision = state.windows[&id].table.revision;
    let _ = state.edit(Action::Create(false));
    let _ = update_at(
        &mut app,
        Some(id),
        Action::Calculated(revision, Some(CellValues::from([(1, "5".into())]))),
    );
    let state = &app.resource_tabs.memos;
    assert_eq!(state.windows[&id].table.results[&1], "5");
    assert!(state.main.table.results.is_empty());
    assert_eq!(state.window_id(1), Some(id));
    assert!(matches!(&state.book.notes[1].body, Body::Sheet(sheet) if raw(sheet, 1) == "=2+3"));
}

#[test]
fn list_order_survives_content_edits_and_archive_round_trip() {
    let mut state = ready();
    for title in ["A", "B", "C"] {
        let _ = state.edit(Action::Create(false));
        let _ = state.edit(Action::Title(title.into()));
    }
    let titles = |state: &State| {
        state.list_indices().iter().map(|&i| state.book.notes[i].title.clone()).collect::<Vec<_>>()
    };
    let _ = state.edit(Action::PressRow(2));
    let _ = state.edit(Action::ReleaseRow(0));
    assert_eq!(titles(&state), ["A", "C", "B"]);
    let _ = state.edit(Action::Select(1));
    let _ = state.edit(Action::Title("B2".into()));
    assert_eq!(titles(&state), ["A", "C", "B2"]);
    let _ = state.edit(Action::ListPin(0));
    assert_eq!(titles(&state), ["B2", "A", "C"]);
    let _ = state.edit(Action::Archive(0));
    assert_eq!(titles(&state), ["A", "C"]);
    let _ = state.edit(Action::BrowseArchive);
    assert_eq!(titles(&state), ["B2"]);
    let _ = state.edit(Action::Archive(0));
    assert!(titles(&state).is_empty());
    let _ = state.edit(Action::BrowseArchive);
    let _ = state.edit(Action::ListPin(0));
    assert_eq!(titles(&state), ["A", "C", "B2"]);
}

#[test]
fn batch_filters_and_deletes_by_stored_index_even_with_a_draft() {
    let mut state = ready();
    for title in ["keep", "match A", "match B"] {
        let _ = state.edit(Action::Create(false));
        let _ = state.edit(Action::Title(title.into()));
    }
    let _ = state.edit(Action::Create(false));
    let _ = state.edit(Action::Search("match".into()));
    let _ = state.edit(Action::Batch(BatchCommand::Toggle(1)));
    let _ = state.edit(Action::Batch(BatchCommand::Invert));
    assert_eq!(state.main.batch.selected.iter().copied().collect::<Vec<_>>(), [2]);
    let _ = state.edit(Action::Batch(BatchCommand::All));
    let _ = state.edit(Action::Batch(BatchCommand::Delete));
    assert_eq!(state.book.notes.len(), 4);
    let _ = state.edit(Action::Batch(BatchCommand::Confirm));
    assert_eq!(state.book.notes.len(), 4);
    let _ = state.edit(Action::BrowseTrash);
    assert_eq!(state.list_indices().len(), 2);
    let _ = state.edit(Action::Batch(BatchCommand::All));
    let _ = state.edit(Action::Batch(BatchCommand::Delete));
    let _ = state.edit(Action::Batch(BatchCommand::Confirm));
    assert_eq!(state.book.notes.len(), 2);
    assert_eq!(state.book.notes[1].title, "keep");
    assert!(matches!(state.edits.as_slice(), [.., Edit::Delete(1), Edit::Delete(0)]));
}

#[test]
fn batch_right_click_preserves_selection_and_places_notes_together() {
    let mut state = ready();
    for title in ["A", "B"] {
        let _ = state.edit(Action::Create(false));
        let _ = state.edit(Action::Title(title.into()));
    }
    let _ = state.edit(Action::Batch(BatchCommand::All));
    let _ = state.edit(Action::ListMenu(Some((1, iced::Point::ORIGIN))));
    let _ = state.edit(Action::BatchPin(true));
    assert!(state.book.notes.iter().all(|note| note.placement.pinned));
    let _ = state.edit(Action::Batch(BatchCommand::All));
    let _ = state.edit(Action::BatchArchive);
    assert!(state.list_indices().is_empty());
    assert!(!state.main.batch.active);
}

#[test]
fn sheet_dimensions_survive_save_and_legacy_sheets_use_defaults() {
    let legacy: Sheet = serde_json::from_str(r#"{"rows":3,"columns":2,"cells":{}}"#).unwrap();
    assert!(legacy.valid() && legacy.column_widths.is_empty() && legacy.row_heights.is_empty());

    let mut state = ready();
    let _ = state.edit(Action::ResizeColumn(1, 315));
    let _ = state.edit(Action::ResizeRow(3, 72));
    let _ = state.edit(Action::ResizeRow(Sheet::MAX_ROWS, 72));
    let _ = state.edit(Action::ResizeColumn(0, 0));
    let Some(Edit::Create(note)) = state.edits.last() else { panic!() };
    let saved: Note = serde_json::from_slice(&serde_json::to_vec(note).unwrap()).unwrap();
    let Body::Sheet(sheet) = saved.body else { panic!() };
    assert!(sheet.valid());
    assert_eq!(sheet.column_widths, [(1, 315)].into());
    assert_eq!(sheet.row_heights, [(3, 72)].into());
}

#[test]
fn date_picker_preserves_header_and_existing_data_until_selection() {
    let mut state = ready();
    let key = Sheet::MAX_COLUMNS + 1;
    for action in [
        Action::SelectCell(key),
        Action::CellValue("2028-02-29".into()),
        Action::SetType(1, ColumnType::Date),
        Action::PickCell(key),
    ] {
        let _ = state.edit(action);
    }
    let Some(Panel::Picker(date, month)) = &state.main.table.panel else { panic!() };
    assert_eq!(date.date().to_string(), "2028-02-29");
    assert_eq!(month.to_string(), "2028-02-01");
    let _ = state.edit(Action::ClosePanel);
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert!(matches!(sheet.cell_type(1), ColumnType::Auto));
    assert_eq!(raw(sheet, key), "2028-02-29");
    let _ = state.edit(Action::PickCell(key));
    let _ = state.edit(Action::CellValue("2028-03-02".into()));
    assert!(state.main.table.panel.is_none());
    let saved: Note =
        serde_json::from_slice(&serde_json::to_vec(&state.book.notes[0]).unwrap()).unwrap();
    let Body::Sheet(sheet) = saved.body else { panic!() };
    assert!(matches!(sheet.cell_type(key), ColumnType::Date));
    assert_eq!(raw(&sheet, key), "2028-03-02");
    assert!(!table::compatible(&ColumnType::Date, "2027-02-29"));
    assert!(!table::compatible(&ColumnType::Time, "24:01"));
    assert!(table::compatible(&ColumnType::DateTime, "2028-02-29 09:30"));
}

#[test]
fn typed_columns_sort_by_value_and_toggle_without_changing_other_cells() {
    let mut state = ready();
    let key = Sheet::MAX_COLUMNS;
    for action in [
        Action::SelectCell(0),
        Action::CellValue("数值".into()),
        Action::SetType(0, ColumnType::Number),
        Action::SelectCell(key),
        Action::CellValue("10".into()),
        Action::SelectCell(key * 2),
        Action::CellValue("2".into()),
        Action::Sort(Some((0, false))),
        Action::SetType(1, ColumnType::Checkbox(CheckboxLabels::default())),
        Action::PickCell(key + 1),
    ] {
        let _ = state.edit(action);
    }
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(&state.main.table.rows(sheet)[..3], &[0, 2, 1]);
    assert_eq!(raw(sheet, key + 1), "TRUE");
    assert_eq!(state.main.table.display(sheet, key + 1), "已选");
    assert_eq!(state.main.table.display(sheet, key * 2 + 1), "");
    let _ = state.edit(Action::PickCell(key + 1));
    let _ = state.edit(Action::SetType(0, ColumnType::Text));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(&state.main.table.rows(sheet)[..3], &[0, 1, 2]);
    assert_eq!(raw(sheet, key + 1), "FALSE");
    assert_eq!(state.main.table.display(sheet, key + 1), "未选");
    assert_eq!(raw(sheet, key), "10");
    assert!(!ColumnType::Choice(vec![("A".into(), [0; 3]), ("A".into(), [1; 3])]).valid());
}

#[test]
fn checkbox_columns_support_custom_labels_default_fallback_and_legacy_json() {
    let legacy: Sheet = serde_json::from_str(
        r#"{"rows":3,"columns":2,"column_types":{"1":"checkbox"},"cells":{}}"#,
    )
    .unwrap();
    assert!(legacy.valid());
    assert!(legacy.column_types.get(&1) == Some(&ColumnType::Checkbox(CheckboxLabels::default())));
    assert_eq!(
        serde_json::to_string(&ColumnType::Checkbox(CheckboxLabels::default())).unwrap(),
        "\"checkbox\""
    );

    let mut state = ready();
    let first = Sheet::MAX_COLUMNS + 1;
    let second = Sheet::MAX_COLUMNS * 2 + 1;
    for action in [
        Action::Checkbox(1, CheckboxLabels::default()),
        Action::CheckboxLabel(true, "已完成".into()),
        Action::CheckboxLabel(false, "待处理".into()),
        Action::SetType(
            1,
            ColumnType::Checkbox(CheckboxLabels {
                checked: "已完成".into(),
                unchecked: "待处理".into(),
            }),
        ),
        Action::PickCell(first),
        Action::SelectCell(second),
        Action::CellValue("FALSE".into()),
    ] {
        let _ = state.edit(action);
    }
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(state.main.table.display(sheet, first), "已完成");
    assert_eq!(state.main.table.display(sheet, second), "待处理");
    assert_eq!(state.main.table.display(sheet, Sheet::MAX_COLUMNS * 3 + 1), "");
    assert!(table::compatible(sheet.cell_type(first), "已完成"));
    assert!(table::compatible(sheet.cell_type(first), "待处理"));
    assert!(!table::compatible(sheet.cell_type(first), "乱填"));

    let saved: Note =
        serde_json::from_slice(&serde_json::to_vec(&state.book.notes[0]).unwrap()).unwrap();
    let Body::Sheet(round_trip) = saved.body else { panic!() };
    assert!(round_trip.valid());
    assert!(
        round_trip.column_types.get(&1)
            == Some(&ColumnType::Checkbox(CheckboxLabels {
                checked: "已完成".into(),
                unchecked: "待处理".into(),
            }))
    );

    let partial = ColumnType::Checkbox(CheckboxLabels {
        checked: "已签收".into(),
        unchecked: String::new(),
    });
    let _ = state.edit(Action::SetType(1, partial));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(state.main.table.display(sheet, first), "已签收");
    assert_eq!(state.main.table.display(sheet, second), "未选");

    for invalid in [
        CheckboxLabels { checked: "相同".into(), unchecked: "相同".into() },
        CheckboxLabels { checked: "未选".into(), unchecked: String::new() },
        CheckboxLabels { checked: String::new(), unchecked: "已选".into() },
        CheckboxLabels { checked: "=1".into(), unchecked: String::new() },
        CheckboxLabels { checked: " 空格 ".into(), unchecked: String::new() },
    ] {
        assert!(!ColumnType::Checkbox(invalid).valid());
    }
}

#[test]
fn choice_columns_reject_custom_input_and_invalid_paste_while_keeping_header_editable() {
    let mut state = ready();
    let cell = Sheet::MAX_COLUMNS + 2;
    let choice = ColumnType::Choice(vec![
        ("待办".into(), [75, 145, 225]),
        ("已完成".into(), [75, 159, 111]),
    ]);
    for action in [
        Action::SetType(2, choice),
        Action::SelectCell(2),
        Action::CellValue("状态".into()),
        Action::SelectCell(cell),
        Action::CellValue("自定义".into()),
        Action::FormulaValue("=A2".into()),
        Action::PickCell(cell),
        Action::ManualInput,
    ] {
        let _ = state.edit(action);
    }
    assert!(state.main.table.panel.is_none());
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(raw(sheet, 2), "状态");
    assert_eq!(raw(sheet, cell), "");

    let _ = state.edit(Action::CellValue("待办".into()));
    let _ = state.edit(Action::FormulaValue("越界输入".into()));
    let Body::Sheet(sheet) = &mut state.book.notes[0].body else { panic!() };
    assert_eq!(raw(sheet, cell), "待办");
    state.main.cell = cell;
    assert!(state.main.table.paste_cells(sheet, &mut state.main.cell, "自定义").is_err());
    assert_eq!(raw(sheet, cell), "待办");
    state.main.table.paste_cells(sheet, &mut state.main.cell, "已完成").unwrap();
    assert_eq!(raw(sheet, cell), "已完成");
    let _ = state.edit(Action::CellValue(String::new()));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(raw(sheet, cell), "");
}

#[test]
fn multi_choice_columns_toggle_options_normalize_paste_and_round_trip() {
    assert!(!ColumnType::MultiChoice(vec![("甲,乙".into(), [0; 3])]).valid());
    assert!(!ColumnType::MultiChoice(vec![("甲，乙".into(), [0; 3])]).valid());
    assert!(
        !ColumnType::MultiChoice(vec![("甲".into(), [0; 3]), ("甲".into(), [1; 3])]).valid()
    );

    let mut state = ready();
    let cell = Sheet::MAX_COLUMNS + 2;
    let options = vec![
        ("前端".into(), [75, 145, 225]),
        ("后端".into(), [75, 159, 111]),
        ("设计".into(), [155, 116, 215]),
    ];
    let multi = ColumnType::MultiChoice(options.clone());
    for action in [
        Action::Options(2, true, vec![("草稿".into(), [75, 145, 225])]),
        Action::OptionLabel(0, "前端".into()),
        Action::SetType(2, multi.clone()),
        Action::SelectCell(2),
        Action::CellValue("标签".into()),
        Action::SelectCell(cell),
        Action::CellValue("自定义".into()),
        Action::CellValue("前端, 前端".into()),
        Action::FormulaValue("=A2".into()),
        Action::PickCell(cell),
        Action::ToggleChoice("设计".into()),
        Action::ToggleChoice("前端".into()),
        Action::ToggleChoice("未知".into()),
    ] {
        let _ = state.edit(action);
    }
    let Some(Panel::MultiPicker(selected)) = &state.main.table.panel else { panic!() };
    assert_eq!(table::format_multi_choice(&options, selected), "前端, 设计");
    let _ = state.edit(Action::ClosePanel);
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(raw(sheet, 2), "标签");
    assert_eq!(raw(sheet, cell), "");

    for action in [
        Action::PickCell(cell),
        Action::ToggleChoice("设计".into()),
        Action::ToggleChoice("前端".into()),
        Action::CellValue("设计, 前端".into()),
    ] {
        let _ = state.edit(action);
    }
    assert!(state.main.table.panel.is_none());
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(raw(sheet, cell), "前端, 设计");
    assert!(table::compatible(&multi, "设计, 前端"));
    assert!(table::compatible(&multi, "前端，后端"));
    assert!(!table::compatible(&multi, "前端, 前端"));
    assert!(!table::compatible(&multi, "前端,"));
    assert!(!table::compatible(&multi, "其他"));

    let _ = state.edit(Action::PickCell(cell));
    let _ = state.edit(Action::ToggleChoice("前端".into()));
    let Some(Panel::MultiPicker(selected)) = &state.main.table.panel else { panic!() };
    let next = table::format_multi_choice(&options, selected);
    let _ = state.edit(Action::CellValue(next));

    let saved: Note =
        serde_json::from_slice(&serde_json::to_vec(&state.book.notes[0]).unwrap()).unwrap();
    let Body::Sheet(round_trip) = saved.body else { panic!() };
    assert!(round_trip.valid());
    assert!(round_trip.column_types.get(&2) == Some(&multi));
    assert_eq!(raw(&round_trip, cell), "设计");

    let Body::Sheet(sheet) = &mut state.book.notes[0].body else { panic!() };
    state.main.cell = cell;
    assert!(state.main.table.paste_cells(sheet, &mut state.main.cell, "前端, 未知").is_err());
    assert!(state.main.table.paste_cells(sheet, &mut state.main.cell, "前端, 前端").is_err());
    assert_eq!(raw(sheet, cell), "设计");
    state.main.table.paste_cells(sheet, &mut state.main.cell, "后端，前端").unwrap();
    assert_eq!(raw(sheet, cell), "前端, 后端");
    let _ = state.edit(Action::CellValue(String::new()));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(raw(sheet, cell), "");
}

#[test]
fn sheet_insert_count_remembers_last_selection_across_menus_resets_and_preferences() {
    let mut state = ready();
    let at = iced::Point::new(100.0, 80.0);
    assert_eq!(state.insert_count(), 1);

    for action in [
        Action::OpenCells(27, at),
        Action::CellMenu(Some(CellMenu::Insert)),
        Action::InsertCount(4),
        Action::CellMenu(Some(CellMenu::Main)),
        Action::CellMenu(Some(CellMenu::Insert)),
    ] {
        let _ = state.edit(action);
    }
    assert_eq!(state.insert_count(), 4);
    assert!(matches!(state.main.table.context, Some((_, CellMenu::Insert))));
    assert!(state.edits.is_empty());
    assert_eq!(state.take_dirty_insert_count(), Some(4));
    assert_eq!(state.take_dirty_insert_count(), None);

    let _ = state.edit(Action::Structure(SheetEdit::RowsBelow(state.insert_count())));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(sheet.rows, 29);
    assert_eq!(state.insert_count(), 4);

    let _ = state.edit(Action::InsertCount(0));
    let _ = state.edit(Action::InsertCount(500));
    assert_eq!(state.insert_count(), 4);

    state.reset();
    assert_eq!(state.insert_count(), 4);
    state.clear_preferences();
    assert_eq!(state.insert_count(), 1);
    state.restore_insert_count(6);
    assert_eq!(state.insert_count(), 6);
}

#[test]
fn sheet_context_preserves_ranges_and_clear_keeps_styles() {
    let mut state = ready();
    let at = iced::Point::new(120.0, 90.0);
    for action in [
        Action::SelectCell(27),
        Action::CellValue("甲".into()),
        Action::SelectCell(28),
        Action::CellValue("乙".into()),
        Action::SelectRange(27, 28),
        Action::Bold,
        Action::OpenCells(28, at),
    ] {
        let _ = state.edit(action);
    }
    assert_eq!(state.main.cell, 27);
    assert_eq!(state.main.table.range_end, Some(28));
    assert!(matches!(state.main.table.context, Some((_, CellMenu::Main))));
    let _ = state.edit(Action::ClearCells);
    assert!(state.main.table.context.is_none());
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    for key in [27, 28] {
        assert!(sheet.cells[&key].bold && raw(sheet, key).is_empty());
    }
    let _ = state.edit(Action::OpenCells(53, at));
    assert_eq!(state.main.cell, 53);
    assert_eq!(state.main.table.range_end, None);
}

#[test]
fn sheet_structure_moves_metadata_and_rejects_overflow_atomically() {
    use SheetEdit::*;
    let mut state = ready();
    let Body::Sheet(sheet) = &mut state.book.notes[0].body else { panic!() };
    sheet.column_widths.insert(1, 180);
    sheet.column_types.insert(1, ColumnType::Text);
    sheet.row_heights.insert(1, 60);
    sheet.cells.entry(27).or_default().value = "数据".into();
    for (edit, expected) in
        [(ColumnsLeft(2), 29), (DeleteColumns, 28), (RowsAbove(1), 54), (DeleteRows, 28)]
    {
        let visible: Vec<_> = (0..sheet.rows).collect();
        assert!(sheet.edit_range(edit, &visible, 1..2, 1..=1).is_some());
        assert_eq!(raw(sheet, expected), "数据");
        assert!(sheet.valid());
    }
    assert_eq!(sheet.column_widths[&2], 180);
    assert!(matches!(sheet.column_types[&2], ColumnType::Text));
    assert_eq!(sheet.row_heights[&1], 60);
    sheet.columns = Sheet::MAX_COLUMNS;
    sheet.cells.entry(51).or_default().value = "边界".into();
    let before = sheet.clone();
    assert!(sheet.edit_range(ShiftRight, &[0, 1], 1..2, 1..=1).is_none());
    assert!(*sheet == before);
}

#[test]
fn sheet_column_drag_moves_hidden_cells_and_keeps_column_settings() {
    let mut state = ready();
    let Body::Sheet(sheet) = &mut state.book.notes[0].body else { panic!() };
    let hidden_cell = Sheet::MAX_COLUMNS + 1;
    sheet.cells.entry(1).or_default().value = "标题".into();
    sheet.cells.entry(2).or_default().value = "相邻".into();
    sheet.cells.entry(hidden_cell).or_default().value = "已筛除".into();
    sheet.cells.entry(hidden_cell).or_default().bold = true;
    sheet.column_types.insert(1, ColumnType::Text);
    sheet.column_widths.insert(1, 180);
    state.main.table.sort = Some((2, true));
    state
        .main
        .table
        .filters
        .insert(Some(1), Filter { query: "其他值".into(), ..Filter::default() });
    assert!(!state.main.table.visible(sheet, 1));

    let _ = state.edit(Action::Structure(SheetEdit::MoveColumn { from: 1, to: 3 }));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(state.main.cell, 3);
    assert_eq!(raw(sheet, 1), "相邻");
    assert_eq!(raw(sheet, 3), "标题");
    assert_eq!(raw(sheet, hidden_cell + 2), "已筛除");
    assert!(sheet.cells[&(hidden_cell + 2)].bold);
    assert_eq!(sheet.column_widths.get(&3), Some(&180));
    assert!(matches!(sheet.column_types.get(&3), Some(ColumnType::Text)));
    assert_eq!(state.main.table.sort, Some((1, true)));
    assert!(state.main.table.filters.contains_key(&Some(3)));
    assert!(!state.main.table.visible(sheet, 1));
    assert!(matches!(state.edits.last(), Some(Edit::Create(note)) if note.valid()));

    let _ = state.edit(Action::Structure(SheetEdit::MoveColumn { from: 3, to: 1 }));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert_eq!(raw(sheet, hidden_cell), "已筛除");
    assert_eq!(raw(sheet, 2), "相邻");
    assert_eq!(state.main.table.sort, Some((2, true)));
    assert!(state.main.table.filters.contains_key(&Some(1)));
}

#[test]
fn sheet_partial_shifts_skip_hidden_rows_and_transpose_clipboard() {
    use SheetEdit::*;
    let mut state = ready();
    let Body::Sheet(sheet) = &mut state.book.notes[0].body else { panic!() };
    state.main.table.paste_transposed(sheet, &mut state.main.cell, "a\tb\tc\nd\te\tf").unwrap();
    assert_eq!(state.main.table.copy_cells(sheet, 0), "a\td\r\nb\te\r\nc\tf\r\n");
    let visible = [0, 2, 3];
    for (edit, dest) in [(ShiftDown, 52), (ShiftUp, 0), (ShiftRight, 1), (ShiftLeft, 0)] {
        assert!(sheet.edit_range(edit, &visible, 0..1, 0..=0).is_some());
        assert_eq!(raw(sheet, dest), "a");
        assert_eq!(raw(sheet, 26), "b");
        assert!(sheet.valid());
    }
}

#[test]
fn quick_add_creates_text_memo_and_syncs_loaded_or_pending_notebook() {
    let mut app = App::new().0;
    let scope = preferences_scope(&gateway_client_endpoint());
    let mut state = ready();
    state.scope = Some(scope.clone());
    app.resource_tabs.memos = state;

    let created = gateway_desktop_settings::CreatedNote {
        revision: 1,
        note: Note {
            placement: Default::default(),
            attachments: vec![],
            title: String::new(),
            modified: 100,
            body: Body::Text("LLM 回复内容".into()),
        },
    };
    let _ = update(&mut app, Action::QuickAdded(scope.clone(), Ok(created)));
    let state = &app.resource_tabs.memos;
    assert_eq!(state.book.revision, 1);
    assert_eq!(state.book.notes.len(), 1);
    assert!(matches!(&state.book.notes[0].body, Body::Text(text) if text == "LLM 回复内容"));
    assert!(state.main.preview);

    let _ = app.resource_tabs.memos.edit(Action::Title("已有标题".into()));
    assert!(app.resource_tabs.memos.status == Status::Pending);
    let _ = quick_add(&mut app, "第二条摘录".into());
    let state = &app.resource_tabs.memos;
    assert_eq!(state.book.notes.len(), 2);
    assert!(matches!(&state.book.notes[0].body, Body::Text(text) if text == "第二条摘录"));
    assert_eq!(state.book.notes[1].title, "已有标题");
    assert_eq!(state.main.selected, 1);
    assert_eq!(state.edits.len(), 2);
}
