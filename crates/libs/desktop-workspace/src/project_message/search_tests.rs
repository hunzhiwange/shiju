use super::is_word_byte;
#[test]
fn word_byte_accepts_ascii_identifier_bytes_only() {
    for byte in *b"aZ0_" {
        assert!(is_word_byte(byte));
    }
    for byte in [b'-', b' ', b'.', 0xFF] {
        assert!(!is_word_byte(byte));
    }
}

#[test]
fn only_an_extra_match_marks_the_search_as_incomplete() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("matches.txt");
    for count in [3000, 3001] {
        std::fs::write(&path, "needle\n".repeat(count)).unwrap();
        for regex in [false, true] {
            let file = path.to_string_lossy().into_owned();
            let (matches, error, truncated) =
                super::search(file.clone(), "needle".into(), true, false, regex, vec![file]);
            assert!(error.is_none());
            assert_eq!(matches.len(), 3000);
            assert_eq!(truncated, count > 3000);
        }
    }
}
