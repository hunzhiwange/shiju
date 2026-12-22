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
    let _ = update(&mut app, Action::Imported(request, Ok(Some(source.into()))));
    let state = &app.resource_tabs.memos;
    assert_eq!(state.book.notes.len(), 2);
    assert_eq!(state.book.notes[1].title, "原备忘录");
    assert!(!state.archive && state.query.is_empty() && state.main.preview);
    let Some(Edit::Create(note)) = state.edits.last() else { panic!() };
    assert!(note.valid() && matches!(&note.body, Body::Text(body) if body == source));
    assert!(state.importing.is_none());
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
            &[Action::ClearFilters, Action::SelectGlobalFilter { blank: true }][..],
            [true, false, false],
        ),
        (&[Action::SelectGlobalFilter { blank: false }][..], [true, true, true]),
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
fn custom_color_applies_to_matching_values_in_one_column_only() {
    let mut state = ready();
    for (key, value) in
        [(4, "Booked"), (30, "Booked"), (56, "Idea"), (81, "Booked"), (82, "Booked")]
    {
        let _ = state.edit(Action::SelectCell(key));
        let _ = state.edit(Action::CellValue(value.into()));
    }
    let color = Fill::Custom([225, 244, 225]);
    let _ = state.edit(Action::ShowColor("#E1F4E1".into()));
    let _ = state.edit(Action::SameValue(true));
    let _ = state.edit(Action::Fill(color));
    let saved = serde_json::to_string(&state.book).unwrap();
    let book: Notebook = serde_json::from_str(&saved).unwrap();
    let Body::Sheet(sheet) = &book.notes[0].body else { panic!() };
    for (&key, cell) in &sheet.cells {
        assert!(cell.fill == if matches!(key, 30 | 82) { color } else { Fill::None });
    }
    let _ = state.edit(Action::Fill(Fill::None));
    let Body::Sheet(sheet) = &state.book.notes[0].body else { panic!() };
    assert!(sheet.cells[&30].fill == color && sheet.cells[&82].fill == Fill::None);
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
    assert_eq!(state.batch.selected.iter().copied().collect::<Vec<_>>(), [2]);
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
    assert!(!state.batch.active);
}
