use super::header::text_diff_status;
use crate::git_panel::utils::FileStatus;

#[test]
fn text_diff_status_distinguishes_file_changes_from_line_changes() {
    assert_eq!(text_diff_status("", "new"), FileStatus::Added);
    assert_eq!(text_diff_status("old", ""), FileStatus::Deleted);
    assert_eq!(text_diff_status("a\n", "a\nb\n"), FileStatus::Modified);
    assert_eq!(text_diff_status("a\nb\n", "a\n"), FileStatus::Modified);
}

#[test]
fn clean_diff_header_title_strips_stats_and_normalizes_whitespace() {
    assert_eq!(
        super::header::clean_diff_header_title(" src/lib.rs   (+3)  （-2） ", "+3", "-2", 3, 2),
        "src/lib.rs"
    );
    assert_eq!(
        super::header::clean_diff_header_title("src/lib.rs +4 -1", "+4", "-1", 4, 1),
        "src/lib.rs"
    );
    assert_eq!(
        super::header::clean_diff_header_title("src/lib.rs (+0) -1", "+0", "-1", 0, 1),
        "src/lib.rs"
    );
    assert_eq!(
        super::header::clean_diff_header_title("src/probe-0.ts  +1-0  cached", "+1", "-0", 1, 0),
        "src/probe-0.ts cached"
    );
}

#[test]
fn text_diff_uses_the_git_file_header_for_every_status() {
    use super::file_view::{file_header, file_title_button};

    for (status, added, deleted) in [
        (FileStatus::Added, 1, 0),
        (FileStatus::Modified, 2, 3),
        (FileStatus::Deleted, 0, 1),
        (FileStatus::Modified, 0, 0),
    ] {
        let title = file_title_button::<()>("file", None, status, None, None, None, None);
        let shared = file_header::view(title, status, true);
        let preview = super::header::build_diff_header::<()>(
            "file".into(),
            status,
            added,
            deleted,
            None,
            None,
            true,
            None,
        );
        assert_eq!(preview.as_widget().tag(), shared.as_widget().tag());
    }
}
