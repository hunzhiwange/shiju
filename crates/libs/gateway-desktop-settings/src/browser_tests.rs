use super::*;

#[test]
fn bookmarks_are_flat_and_cannot_embed_credentials() {
    let mut data = BrowserData::default();
    data.bookmarks.push(Bookmark {
        name: "Example".into(),
        url: "https://example.com".into(),
        folder: "Work".into(),
    });
    assert!(data.valid());
    for folder in ["a/b", "a\\b"] {
        data.bookmarks[0].folder = folder.into();
        assert!(!data.valid());
    }
    data.bookmarks[0].folder.clear();
    for url in ["file:///tmp/page", "https://user:pass@example.com"] {
        data.bookmarks[0].url = url.into();
        assert!(!data.valid());
    }
}

#[test]
fn vault_keys_are_canonical_https_origins() {
    let mut data = BrowserData::default();
    for site in ["http://example.com", "https://example.com/path", "https://example.com:443"] {
        data.logins.insert(site.into(), vec![0; 64]);
        assert!(!data.valid());
        data.logins.clear();
    }
    data.logins.insert("https://example.com".into(), vec![0; 64]);
    assert!(data.valid());
    data.logins.insert("https://example.com".into(), vec![0; 8]);
    assert!(!data.valid());
}
