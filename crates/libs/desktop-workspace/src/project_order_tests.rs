use super::ProjectOrder;

#[test]
fn project_order_keeps_default_order_until_edited_and_restores_pins() {
    let mut order = ProjectOrder::default();
    let mut paths = ["c", "a", "b"];
    order.sort(&mut paths, |path| path);
    assert_eq!(paths, ["c", "a", "b"]);

    order.toggle_pin("a");
    order.toggle_pin("b");
    let mut order: ProjectOrder =
        serde_json::from_value(serde_json::to_value(order).unwrap()).unwrap();
    order.sort(&mut paths, |path| path);
    assert_eq!(paths, ["b", "a", "c"]);
    assert_eq!(order.neighbors(&paths, "b"), (None, Some("a")));
    assert_eq!(order.neighbors(&paths, "a"), (Some("b"), None));
    assert_eq!(order.neighbors(&paths, "c"), (None, None));
    assert!(!order.move_to(&paths, &paths, "b", "c"));
    assert!(order.move_to(&paths, &paths, "b", "a"));
    order.sort(&mut paths, |path| path);
    assert_eq!(paths, ["a", "b", "c"]);

    order.toggle_pin("a");
    order.sort(&mut paths, |path| path);
    assert_eq!(paths, ["b", "a", "c"]);
    assert!(!order.is_pinned("a"));
}

#[test]
fn project_order_moves_only_visible_slots() {
    let mut order = ProjectOrder::default();
    let paths = ["a", "hidden", "b", "c"];
    assert!(order.move_to(&paths, &["a", "b", "c"], "a", "c"));
    assert!(!order.move_to(&paths, &["a", "b", "c"], "a", "hidden"));

    let mut reloaded = ["c", "new", "b", "hidden", "a"];
    order.sort(&mut reloaded, |path| path);
    assert_eq!(reloaded, ["b", "hidden", "c", "a", "new"]);
}

#[test]
fn project_order_sorts_each_pin_group_by_name_and_keeps_other_slots() {
    let mut order: ProjectOrder = serde_json::from_value(serde_json::json!({
        "pinned": ["pin-a", "pin-other", "pin-z"],
        "paths": ["pin-z", "pin-other", "pin-a", "regular-z", "regular-other", "regular-b"],
    }))
    .unwrap();
    let projects = [
        ("pin-a", "alpha"),
        ("pin-z", "Zulu"),
        ("regular-z", "Zulu"),
        ("regular-b", "bETA"),
        ("regular-a2", "ALPHA"),
        ("regular-a1", "alpha"),
        ("regular-z", "aardvark"),
    ];
    order.sort_by_name(&projects);
    order.sort_by_name(&projects);
    order.sort_by_name(&[]);

    let mut rows = [
        "regular-z", "pin-z", "regular-a2", "regular-b", "pin-other", "regular-other", "regular-a1",
        "pin-a",
    ];
    order.sort(&mut rows, |path| path);
    assert_eq!(
        rows,
        [
            "pin-a", "pin-other", "pin-z", "regular-a1", "regular-other", "regular-a2", "regular-b",
            "regular-z",
        ]
    );
}
