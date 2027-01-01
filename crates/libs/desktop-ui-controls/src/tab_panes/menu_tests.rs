#[test]
fn tab_neighbors_follow_display_order_and_stop_at_each_end() {
    let tabs = [17, 15, 16];
    assert_eq!(super::tab_neighbors(&tabs, 17), [None, Some(15)]);
    assert_eq!(super::tab_neighbors(&tabs, 15), [Some(17), Some(16)]);
    assert_eq!(super::tab_neighbors(&tabs, 16), [Some(15), None]);
    assert_eq!(super::tab_neighbors(&[17], 17), [None, None]);
    assert_eq!(super::tab_neighbors(&tabs, 99), [None, None]);
}
