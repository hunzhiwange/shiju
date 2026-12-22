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
    assert_eq!(selected.images.len(), 1);
    let (range, file) = &selected.images[0];
    assert_eq!(&selected.text[range.clone()], "插图.png");
    assert_eq!(file, "file");
}

#[test]
fn context_click_on_image_identifies_only_that_attachment() {
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(90.0, 30.0));
    let mut fragments = Fragments::new(bounds);
    let id = FragmentId { section: 0, row: 1, column: 0 };
    let mut geometry = Geometry::new(id, "pic.jpg", Paragraph::default());
    geometry.image = Some("photo".into());
    fragments.items.push(Fragment { geometry, bounds, visible: Some(bounds) });
    let selected = fragments.text_at(bounds.center()).unwrap();
    assert_eq!(selected.images, vec![(0..7, "photo".to_owned())]);
    assert!(fragments.text_at(Point::new(95.0, 0.0)).is_none());
}
