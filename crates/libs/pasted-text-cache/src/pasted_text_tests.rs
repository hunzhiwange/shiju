use std::path::Path;

use super::{
    PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS, cache_large_pasted_text, document_reference,
    exceeds_threshold,
};
#[cfg(not(target_arch = "wasm32"))]
use super::{cache_large_pasted_text_in, default_cache_dir, sha256_hex};

#[test]
fn cache_large_pasted_text_keeps_text_at_or_below_threshold() {
    let ascii = "x".repeat(PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS);
    assert!(!exceeds_threshold(&ascii));
    assert_eq!(cache_large_pasted_text(&ascii).unwrap(), None);

    let multibyte = "中".repeat(PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS);
    assert!(!exceeds_threshold(&multibyte));
    assert_eq!(cache_large_pasted_text(&multibyte).unwrap(), None);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cache_large_pasted_text_persists_text_above_threshold_in_controlled_temp_subdirectory() {
    let text = "中".repeat(PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS + 1);
    assert!(exceeds_threshold(&text));
    let path = cache_large_pasted_text(&text).unwrap().expect("large paste should be cached");

    assert_eq!(path.parent(), Some(default_cache_dir().as_path()));
    assert!(path.starts_with(std::env::temp_dir()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    let _ = std::fs::remove_file(path);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cache_large_pasted_text_deduplicates_identical_content_and_prunes_old_files() {
    let dir = tempfile::tempdir().unwrap();
    let base = "a".repeat(PASTED_TEXT_FILE_REFERENCE_THRESHOLD_CHARS + 10);

    let first = cache_large_pasted_text_in(dir.path(), &base, 4)
        .unwrap()
        .expect("first large paste should be cached");
    let second = cache_large_pasted_text_in(dir.path(), &base, 4)
        .unwrap()
        .expect("identical large paste should reuse path");
    assert_eq!(first, second);

    let mut paths = vec![first];
    for idx in 0..6 {
        let content = format!("{base}-{idx}");
        std::thread::sleep(std::time::Duration::from_millis(5));
        let path = cache_large_pasted_text_in(dir.path(), &content, 4)
            .unwrap()
            .expect("distinct large paste should be cached");
        paths.push(path);
    }

    let remaining = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".txt"))
        .collect::<Vec<_>>();
    assert_eq!(remaining.len(), 4);
    assert!(paths.last().unwrap().exists());
    assert!(!paths[0].exists());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn sha256_hex_matches_nist_vectors() {
    assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn document_reference_uses_document_marker() {
    assert_eq!(document_reference(Path::new("/tmp/pasted.txt")), "[DOCUMENT:/tmp/pasted.txt]");
}
