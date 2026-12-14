use super::*;
#[test]
fn slash_filter_uses_supplied_vibe_window_data() {
    let items = vec![
        V3SelectionItem::new("search", "Search"),
        V3SelectionItem::new("settings", "Settings"),
    ];
    assert_eq!(filter_slash_commands(&items, "set")[0].id, "settings");
}
