use super::{TAB_MAX_WIDTH, tab_width, visible_tab_widths};

#[test]
fn resource_tabs_fit_short_titles_and_cap_long_titles() {
    let short = tab_width("终端");
    assert_eq!(short, tab_width("用量"));
    assert!(short < TAB_MAX_WIDTH);
    assert_eq!(tab_width("这是一个很长的网页标题"), TAB_MAX_WIDTH);

    let widths = [short, short];
    assert_eq!(visible_tab_widths(&widths, None, 206.0, true, false), [Some(short); 2]);
}

#[test]
fn resource_tab_overflow_reserves_space_for_the_selected_tab() {
    let short = tab_width("用量");
    let widths = [short, short, TAB_MAX_WIDTH];
    assert_eq!(
        visible_tab_widths(&widths, Some(2), 270.0, true, false),
        [Some(short), None, Some(TAB_MAX_WIDTH)],
    );
    assert_eq!(visible_tab_widths(&widths, Some(2), 156.0, true, false), [None, None, Some(92.0)],);
}
