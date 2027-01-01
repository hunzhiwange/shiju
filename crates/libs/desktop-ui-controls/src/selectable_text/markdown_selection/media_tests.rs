use super::*;

#[test]
fn reversed_selection_keeps_image_ranges_and_table_columns_in_document_order() {
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(90.0, 30.0));
    let mut fragments = Fragments::new(bounds);
    let id = |row, column| FragmentId { section: 0, row, column };
    let mut push = |row, column, text: &str, image: Option<&str>| {
        let mut geometry = Geometry::new(id(row, column), text, Paragraph::default());
        geometry.image = image.map(Arc::from);
        fragments.items.push(Fragment { geometry, bounds, visible: Some(bounds) });
    };
    push(2, 1, "乙方", None);
    push(1, 0, "插图.png", Some("file"));
    push(2, 0, "甲", None);
    push(0, 0, "第一行", None);
    let selected = fragments
        .selected(
            Position { fragment: id(2, 1), byte: "乙".len() },
            Position { fragment: id(0, 0), byte: "第".len() },
        )
        .unwrap();
    assert_eq!(selected.text, "一行\n插图.png\n甲\t乙");
    assert!(selected.has_note_text());
    assert_eq!(selected.images.len(), 1);
    let (range, file) = &selected.images[0];
    assert_eq!(&selected.text[range.clone()], "插图.png");
    assert_eq!(file, "file");
}

#[test]
fn context_click_on_image_preserves_drag_selection_when_it_includes_the_image() {
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(90.0, 30.0));
    let mut fragments = Fragments::new(bounds);
    let id = FragmentId { section: 0, row: 1, column: 0 };
    let mut geometry = Geometry::new(id, "pic.jpg", Paragraph::default());
    geometry.image = Some("photo".into());
    fragments.items.push(Fragment { geometry, bounds, visible: Some(bounds) });
    let selected = fragments.text_at(bounds.center(), None).unwrap();
    assert!(!selected.has_note_text());
    assert_eq!(selected.images, vec![(0..7, "photo".to_owned())]);
    let before = Position { fragment: FragmentId { row: 0, ..id }, byte: 0 };
    let after = Position { fragment: FragmentId { row: 2, ..id }, byte: 0 };
    let mixed = SelectedContent {
        text: "标题\npic.jpg".into(),
        images: vec![(7..14, "photo".into())],
    };
    let copied = fragments.text_at(bounds.center(), Some((&mixed, (after, before)))).unwrap();
    assert_eq!(copied.text, mixed.text);
    assert_eq!(copied.images, mixed.images);

    let end = Position { fragment: id, byte: 0 };
    let text = SelectedContent::plain("标题".into());
    let selection = Some((&text, (before, end)));
    assert_eq!(fragments.text_at(bounds.center(), selection).unwrap().text, "pic.jpg");
    assert!(fragments.text_at(Point::new(95.0, 0.0), None).is_none());
}

#[test]
fn preview_menu_offers_both_note_targets_for_text_and_keeps_image_copy() {
    let i18n = I18n::new(config_ui::DesktopLocale::English);
    for (allow_notes, media) in [(true, false), (false, true), (true, true)] {
        let actions = std::cell::RefCell::new(Vec::new());
        let _menu = selectable_menu(i18n, false, allow_notes, media, |action| {
            actions.borrow_mut().push(action);
            action
        });
        let actions = actions.borrow();
        assert_eq!(actions.first(), Some(&TextContextAction::Copy));
        assert_eq!(actions.contains(&TextContextAction::Google), !media);
        for target in crate::text_editor_context_menu::NoteTarget::ALL {
            assert_eq!(actions.contains(&TextContextAction::AddNote(target)), allow_notes);
        }
    }
}

#[test]
fn partial_and_reverse_drag_copy_whole_tag_sources() {
    let id = FragmentId { section: 0, row: 0, column: 0 };
    let mut geometry = Geometry::new(id, "前审查后", Paragraph::default());
    geometry.tags = vec![InlineTag {
        span: 1,
        range: 3..9,
        tip: String::new(),
        source: "[[skill:bundled:review]]".into(),
        icon: crate::composer_icons::ComposerIcon::Skill.handle(),
    }]
    .into();
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(120.0, 30.0));
    let mut fragments = Fragments::new(bounds);
    fragments.items.push(Fragment { geometry, bounds, visible: Some(bounds) });
    let pos = |byte| Position { fragment: id, byte };
    assert_eq!(fragments.selected(pos(6), pos(0)).unwrap().text, "前[[skill:bundled:review]]");
    assert_eq!(fragments.selected(pos(6), pos(12)).unwrap().text, "[[skill:bundled:review]]后");
    assert_eq!(fragments.selected(pos(9), pos(12)).unwrap().text, "后");
}
